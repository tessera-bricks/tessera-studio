// The Tessera.app launcher (macOS). The studio is a plain winit program: it does not receive "open this document" from the Finder.
// This small background application does: it is what a double-click on a .tsra, .mpd or .ldr starts, and it hands each file to
// the studio (`studio <file>`, one window per file), then quits when nothing more comes.
#import <Cocoa/Cocoa.h>

@interface Launcher : NSObject <NSApplicationDelegate>
@property(nonatomic) BOOL received;
@property(nonatomic, strong) NSTimer *quitTimer;
@end

@implementation Launcher

// The studio application, a bundle of its own inside this one: it is a regular application (Dock icon, menu bar) while this
// launcher is invisible. Opened through LaunchServices, so macOS knows it for what it is.
- (NSURL *)studio {
    return [[NSBundle mainBundle].bundleURL URLByAppendingPathComponent:@"Contents/Resources/Studio/Tessera.app"];
}

- (void)start:(NSArray<NSString *> *)arguments {
    NSWorkspaceOpenConfiguration *configuration = [NSWorkspaceOpenConfiguration configuration];
    configuration.arguments = arguments;
    configuration.createsNewApplicationInstance = YES; // one window (one process) per file
    configuration.activates = YES;
    [[NSWorkspace sharedWorkspace] openApplicationAtURL:[self studio] configuration:configuration completionHandler:^(NSRunningApplication *app, NSError *error) {
        if (error) NSLog(@"Tessera: cannot start the studio: %@", error);
    }];
}

// Quit once a moment has passed with no other file coming (a selection of several files arrives as one event, a second
// double-click later starts this launcher again).
- (void)quitSoon {
    [self.quitTimer invalidate];
    self.quitTimer = [NSTimer scheduledTimerWithTimeInterval:2.0 repeats:NO block:^(NSTimer *t) { [NSApp terminate:nil]; }];
}

- (void)application:(NSApplication *)application openURLs:(NSArray<NSURL *> *)urls {
    self.received = YES;
    for (NSURL *url in urls) {
        if (url.isFileURL) [self start:@[ @"studio", url.path ]];
    }
    [self quitSoon];
}

- (void)applicationDidFinishLaunching:(NSNotification *)notification {
    // Opened by itself (no document): the studio on an empty model. Files, when there are, arrive just after launch.
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(0.7 * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{
        if (!self.received) {
            [self start:@[ @"studio" ]];
            [self quitSoon];
        }
    });
}

@end

int main(int argc, const char *argv[]) {
    @autoreleasepool {
        NSApplication *app = [NSApplication sharedApplication];
        Launcher *launcher = [[Launcher alloc] init];
        app.delegate = launcher;
        [app setActivationPolicy:NSApplicationActivationPolicyProhibited];
        [app run];
    }
    return 0;
}
