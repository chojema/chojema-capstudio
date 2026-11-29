#import <CoreGraphics/CoreGraphics.h>
#import <Foundation/Foundation.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>
#include <unistd.h>

// The optional capture APIs are guarded through Foundation's runtime version check.
#pragma clang diagnostic ignored "-Wunguarded-availability-new"

static bool macos_at_least(NSInteger major, NSInteger minor) {
    return [NSProcessInfo.processInfo isOperatingSystemAtLeastVersion:(NSOperatingSystemVersion){major, minor, 0}];
}


char *capstudio_capture_sources(bool includeWindows) {
    @autoreleasepool {
        uint32_t count = 0;
        if (CGGetActiveDisplayList(0, NULL, &count) != kCGErrorSuccess) return NULL;
        NSMutableData *buffer = [NSMutableData dataWithLength:count * sizeof(CGDirectDisplayID)];
        CGDirectDisplayID *ids = buffer.mutableBytes;
        if (count && CGGetActiveDisplayList(count, ids, &count) != kCGErrorSuccess) return NULL;
        NSMutableArray *displays = [NSMutableArray array];
        for (uint32_t i = 0; i < count; ++i) {
            CGRect bounds = CGDisplayBounds(ids[i]);
            [displays addObject:@{
                @"id": [@(ids[i]) stringValue], @"x": @((int32_t)bounds.origin.x),
                @"y": @((int32_t)bounds.origin.y), @"width": @((uint32_t)bounds.size.width),
                @"height": @((uint32_t)bounds.size.height)
            }];
        }
        NSMutableArray *windows = [NSMutableArray array];
        bool windowSupported = false;
        if (macos_at_least(15, 0)) {
            windowSupported = true;
            if (includeWindows) {
                NSArray *items = CFBridgingRelease(CGWindowListCopyWindowInfo(
                    kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID));
                for (NSDictionary *item in items) {
                    if ([item[(__bridge NSString *)kCGWindowLayer] intValue] != 0 ||
                        [item[(__bridge NSString *)kCGWindowOwnerPID] intValue] == getpid()) continue;
                    NSString *owner = item[(__bridge NSString *)kCGWindowOwnerName];
                    NSNumber *number = item[(__bridge NSString *)kCGWindowNumber];
                    if (!owner.length || !number) continue;
                    NSString *name = item[(__bridge NSString *)kCGWindowName];
                    NSString *title = name.length ? [NSString stringWithFormat:@"%@ — %@", owner, name] : owner;
                    [windows addObject:@{ @"id": number.stringValue, @"title": title }];
                }
            }
        }
        NSData *data = [NSJSONSerialization dataWithJSONObject:@{@"displays": displays, @"windows": windows,
            @"windowSupported": @(windowSupported)} options:0 error:NULL];
        NSString *json = [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
        return json ? strdup(json.UTF8String) : NULL;
    }
}

bool capstudio_screen_permission(void) {
    if (macos_at_least(10, 15)) return CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess();
    return true;
}

API_AVAILABLE(macos(15.0))
@interface CapStudioWindowRecording : NSObject <SCRecordingOutputDelegate>
@property SCStream *stream;
@property SCRecordingOutput *output;
@property dispatch_semaphore_t started;
@property dispatch_semaphore_t finished;
@property (atomic) NSError *failure;
@end

@implementation CapStudioWindowRecording
- (void)recordingOutputDidStartRecording:(SCRecordingOutput *)output {
    dispatch_semaphore_signal(self.started);
}
- (void)recordingOutputDidFinishRecording:(SCRecordingOutput *)output {
    dispatch_semaphore_signal(self.finished);
}
- (void)recordingOutput:(SCRecordingOutput *)output didFailWithError:(NSError *)error {
    self.failure = error;
    dispatch_semaphore_signal(self.started);
    dispatch_semaphore_signal(self.finished);
}
@end

static bool wait_for(dispatch_semaphore_t signal) {
    return dispatch_semaphore_wait(signal, dispatch_time(DISPATCH_TIME_NOW, 10 * NSEC_PER_SEC)) == 0;
}

void *capstudio_start_window(uint32_t id, const char *path, char **message) {
    @autoreleasepool {
        if (macos_at_least(15, 0)) {
            __block SCWindow *selected;
            __block NSError *lookupError;
            dispatch_semaphore_t ready = dispatch_semaphore_create(0);
            [SCShareableContent getShareableContentExcludingDesktopWindows:YES onScreenWindowsOnly:YES
                completionHandler:^(SCShareableContent *content, NSError *error) {
                    lookupError = error;
                    for (SCWindow *window in content.windows) {
                        if (window.windowID == id) { selected = window; break; }
                    }
                    dispatch_semaphore_signal(ready);
                }];
            if (!wait_for(ready) || !selected) {
                *message = strdup((lookupError.localizedDescription ?: @"The selected window is no longer available.").UTF8String);
                return NULL;
            }

            SCContentFilter *filter = [[SCContentFilter alloc] initWithDesktopIndependentWindow:selected];
            SCStreamConfiguration *config = [SCStreamConfiguration new];
            config.width = MAX(2, ((size_t)(filter.contentRect.size.width * filter.pointPixelScale)) & ~(size_t)1);
            config.height = MAX(2, ((size_t)(filter.contentRect.size.height * filter.pointPixelScale)) & ~(size_t)1);
            config.minimumFrameInterval = CMTimeMake(1, 30);
            config.showsCursor = NO;
            config.ignoreShadowsSingleWindow = YES;

            CapStudioWindowRecording *session = [CapStudioWindowRecording new];
            session.started = dispatch_semaphore_create(0);
            session.finished = dispatch_semaphore_create(0);
            session.stream = [[SCStream alloc] initWithFilter:filter configuration:config delegate:nil];
            SCRecordingOutputConfiguration *outputConfig = [SCRecordingOutputConfiguration new];
            outputConfig.outputURL = [NSURL fileURLWithFileSystemRepresentation:path isDirectory:NO relativeToURL:nil];
            session.output = [[SCRecordingOutput alloc] initWithConfiguration:outputConfig delegate:session];
            NSError *error;
            if (![session.stream addRecordingOutput:session.output error:&error]) {
                *message = strdup((error.localizedDescription ?: @"Could not configure window recording.").UTF8String);
                return NULL;
            }
            [session.stream startCaptureWithCompletionHandler:^(NSError *startError) {
                if (startError) {
                    session.failure = startError;
                    dispatch_semaphore_signal(session.started);
                }
            }];
            if (!wait_for(session.started) || session.failure) {
                [session.stream stopCaptureWithCompletionHandler:nil];
                *message = strdup((session.failure.localizedDescription ?: @"Window recording did not start.").UTF8String);
                return NULL;
            }
            return (__bridge_retained void *)session;
        }
        *message = strdup("App-window recording requires macOS 15 or later.");
        return NULL;
    }
}

char *capstudio_stop_window(void *handle) {
    @autoreleasepool {
        if (macos_at_least(15, 0)) {
            CapStudioWindowRecording *session = CFBridgingRelease(handle);
            [session.stream stopCaptureWithCompletionHandler:^(NSError *error) {
                if (error) {
                    session.failure = error;
                    dispatch_semaphore_signal(session.finished);
                }
            }];
            if (!wait_for(session.finished) || session.failure) {
                return strdup((session.failure.localizedDescription ?: @"Window recording could not finish.").UTF8String);
            }
            session.output = nil;
            session.stream = nil;
        }
        return NULL;
    }
}
