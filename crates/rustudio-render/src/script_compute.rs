//! Bounded, script-callable GPU vector compute.
//!
//! Plugins can dispatch a small set of validated element-wise kernels through
//! `plugin:RunGpuCompute(operation, values, scalar?)`. The implementation
//! uses a private offscreen wgpu device and storage buffers; it does not hand
//! scripts raw device handles or arbitrary WGSL.

use std::collections::HashMap;

const WORKGROUP_SIZE: u32 = 64;
const MAX_VALUES: usize = 65_536;
const MAX_WORKGROUPS: u32 = 1_024;

fn operation_expression(operation: &str) -> Option<(&'static str, &'static str)> {
    Some(match operation {
        "add" => ("add", "x + params.value.x"),
        "subtract" => ("subtract", "x - params.value.x"),
        "multiply" => ("multiply", "x * params.value.x"),
        "divide" => ("divide", "x / params.value.x"),
        "square" => ("square", "x * x"),
        "sqrt" => ("sqrt", "sqrt(max(x, 0.0))"),
        "abs" => ("abs", "abs(x)"),
        "sin" => ("sin", "sin(x)"),
        "cos" => ("cos", "cos(x)"),
        "clamp01" => ("clamp01", "clamp(x, 0.0, 1.0)"),
        _ => return None,
    })
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::*;
    use std::sync::{Mutex, OnceLock};
    use std::time::Duration;

    use egui_wgpu::wgpu;
    use wgpu::util::DeviceExt;

    struct Context {
        _instance: wgpu::Instance,
        device: wgpu::Device,
        queue: wgpu::Queue,
        pipelines: HashMap<&'static str, wgpu::ComputePipeline>,
        max_values: usize,
    }

    static CONTEXT: OnceLock<Result<Mutex<Context>, String>> = OnceLock::new();

    fn init() -> Result<Mutex<Context>, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
            ..Default::default()
        }))
        .map_err(|e| format!("No GPU adapter is available: {e}"))?;

        let downlevel = adapter.get_downlevel_capabilities();
        if !downlevel.flags.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS) {
            return Err(format!(
                "{} does not expose compute shaders through wgpu",
                adapter.get_info().name
            ));
        }

        let adapter_limits = adapter.limits();
        if adapter_limits.max_storage_buffers_per_shader_stage == 0
            || adapter_limits.max_storage_buffer_binding_size < 4
            || adapter_limits.max_compute_invocations_per_workgroup < WORKGROUP_SIZE
            || adapter_limits.max_compute_workgroups_per_dimension == 0
        {
            return Err("The active GPU has insufficient storage-buffer or compute limits".to_string());
        }

        let descriptor = wgpu::DeviceDescriptor {
            label: Some("Rustudio Script GPU Compute"),
            required_features: wgpu::Features::empty(),
            required_limits: crate::gpu_caps::required_limits(&adapter_limits),
            ..Default::default()
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&descriptor))
            .map_err(|e| format!("GPU device creation failed: {e}"))?;

        let device_limits = device.limits();
        let max_binding_values = (device_limits.max_storage_buffer_binding_size as usize) / 4;
        let max_buffer_values = (device_limits.max_buffer_size / 4) as usize;
        let max_group_values = (device_limits.max_compute_workgroups_per_dimension.min(MAX_WORKGROUPS)
            * WORKGROUP_SIZE) as usize;
        let max_values = MAX_VALUES.min(max_binding_values).min(max_buffer_values).min(max_group_values);
        if max_values == 0 {
            return Err("The GPU does not support a usable compute buffer".to_string());
        }

        log::info!(
            target: "rustudio::gpu",
            "script compute ready on {} ({:?}), maximum input {} f32 values",
            adapter.get_info().name,
            adapter.get_info().backend,
            max_values
        );

        Ok(Mutex::new(Context {
            _instance: instance,
            device,
            queue,
            pipelines: HashMap::new(),
            max_values,
        }))
    }

    fn context() -> Result<&'static Mutex<Context>, String> {
        match CONTEXT.get_or_init(init) {
            Ok(ctx) => Ok(ctx),
            Err(e) => Err(e.clone()),
        }
    }

    impl Context {
        fn pipeline(
            &mut self,
            operation: &'static str,
            expression: &'static str,
        ) -> Result<wgpu::ComputePipeline, String> {
            if let Some(pipeline) = self.pipelines.get(operation) {
                return Ok(pipeline.clone());
            }

            let source = format!(
                r#"
struct Params {{
    value: vec4<f32>,
}};
@group(0) @binding(0) var<storage, read_write> values: array<f32>;
@group(0) @binding(1) var<uniform> params: Params;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {{
    let i = gid.x;
    if (i >= u32(params.value.y)) {{
        return;
    }}
    let x = values[i];
    values[i] = {expression};
}}
"#
            );
            let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
            let module = self.device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Rustudio script compute kernel"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            let pipeline = self.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(operation),
                layout: None,
                module: &module,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                cache: None,
            });
            if let Some(error) = crate::gpu_caps::pop_error_scope(scope) {
                return Err(format!("GPU kernel validation failed: {error}"));
            }
            self.pipelines.insert(operation, pipeline.clone());
            Ok(pipeline)
        }

        fn dispatch(
            &mut self,
            operation: &'static str,
            expression: &'static str,
            values: &[f32],
            scalar: f32,
        ) -> Result<Vec<f32>, String> {
            if values.is_empty() {
                return Ok(Vec::new());
            }
            if values.len() > self.max_values {
                return Err(format!(
                    "GPU input is too large: {} values (maximum {})",
                    values.len(),
                    self.max_values
                ));
            }
            if !scalar.is_finite() || values.iter().any(|v| !v.is_finite()) {
                return Err("GPU inputs must contain only finite f32 values".to_string());
            }
            if operation == "divide" && scalar.abs() < f32::EPSILON {
                return Err("GPU division by zero is not allowed".to_string());
            }

            let pipeline = self.pipeline(operation, expression)?;
            let byte_len = (values.len() * std::mem::size_of::<f32>()) as u64;
            let data = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Rustudio script compute input/output"),
                contents: bytemuck::cast_slice(values),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            });
            let params_data = [scalar, values.len() as f32, 0.0, 0.0];
            let params = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Rustudio script compute parameters"),
                contents: bytemuck::cast_slice(&params_data),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Rustudio script compute bindings"),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: data.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: params.as_entire_binding(),
                    },
                ],
            });
            let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Rustudio script compute readback"),
                size: byte_len,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });

            let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Rustudio script compute encoder"),
            });
            {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("Rustudio script compute pass"),
                    timestamp_writes: None,
                });
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &bind_group, &[]);
                pass.dispatch_workgroups((values.len() as u32).div_ceil(WORKGROUP_SIZE), 1, 1);
            }
            encoder.copy_buffer_to_buffer(&data, 0, &readback, 0, byte_len);
            self.queue.submit([encoder.finish()]);

            let slice = readback.slice(..);
            let (tx, rx) = std::sync::mpsc::channel();
            slice.map_async(wgpu::MapMode::Read, move |result| {
                let _ = tx.send(result);
            });
            self.device
                .poll(wgpu::PollType::wait_indefinitely())
                .map_err(|e| format!("GPU readback poll failed: {e}"))?;
            rx.recv_timeout(Duration::from_secs(8))
                .map_err(|_| "GPU readback timed out".to_string())?
                .map_err(|e| format!("GPU readback mapping failed: {e}"))?;

            let mapped = slice
                .get_mapped_range()
                .map_err(|e| format!("GPU readback mapping view failed: {e:?}"))?;
            let result = bytemuck::cast_slice::<u8, f32>(&mapped).to_vec();
            drop(mapped);
            readback.unmap();
            if result.iter().any(|v| !v.is_finite()) {
                return Err("GPU kernel produced a non-finite result".to_string());
            }
            Ok(result)
        }
    }

    pub(super) fn dispatch_f32(
        operation: &str,
        values: &[f32],
        scalar: f32,
    ) -> Result<Vec<f32>, String> {
        let (operation, expression) = super::operation_expression(operation)
            .ok_or_else(|| "Unsupported GPU operation; use add, subtract, multiply, divide, square, sqrt, abs, sin, cos, or clamp01".to_string())?;
        let ctx = context()?;
        let mut ctx = ctx.lock().map_err(|_| "GPU compute context is unavailable".to_string())?;
        ctx.dispatch(operation, expression, values, scalar)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_f32(operation: &str, values: &[f32], scalar: f32) -> Result<Vec<f32>, String> {
    native::dispatch_f32(operation, values, scalar)
}

#[cfg(target_arch = "wasm32")]
pub fn dispatch_f32(_operation: &str, _values: &[f32], _scalar: f32) -> Result<Vec<f32>, String> {
    Err("Plugin GPU compute is not available in the Web build".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_operations_are_allowlisted() {
        assert_eq!(operation_expression("multiply").map(|v| v.0), Some("multiply"));
        assert!(operation_expression("wgsl").is_none());
    }
}
