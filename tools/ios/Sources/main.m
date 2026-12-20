#import <Foundation/Foundation.h>

extern void studio_ios_init_bridge(void);
extern int studio_ios_main(void);

int main(int argc, char *argv[]) {
    (void)argc;
    (void)argv;
    @autoreleasepool {
        studio_ios_init_bridge();
        // winit 0.30 invokes UIApplicationMain inside EventLoop::run_app.
        return studio_ios_main();
    }
}
