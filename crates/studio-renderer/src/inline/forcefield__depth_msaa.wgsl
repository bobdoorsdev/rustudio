
@group(0) @binding(1) var depth_tex: texture_depth_multisampled_2d;
fn sample_depth(px: vec2<i32>) -> f32 {
    return textureLoad(depth_tex, px, 0);
}
