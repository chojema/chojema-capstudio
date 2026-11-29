#import <AVFoundation/AVFoundation.h>
#import <CoreGraphics/CoreGraphics.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>

#pragma clang diagnostic ignored "-Wunguarded-availability-new"

typedef struct { double x, y, width, height; } CaptureBounds;
typedef struct { double x, y; uint32_t buttons; bool visible; } CursorSample;

uint64_t capstudio_clock_ns(void) {
    CMTime time = CMClockGetTime(CMClockGetHostTimeClock());
    return (uint64_t)CMTimeConvertScale(time, 1000000000, kCMTimeRoundingMethod_RoundTowardZero).value;
}

bool capstudio_window_bounds(uint32_t id, CaptureBounds *bounds) {
    @autoreleasepool {
        NSArray *items = CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionIncludingWindow, id));
        NSDictionary *item = items.firstObject;
        NSDictionary *value = item[(__bridge NSString *)kCGWindowBounds];
        CGRect rect;
        if (!value || !CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)value, &rect)) return false;
        *bounds = (CaptureBounds){rect.origin.x, rect.origin.y, rect.size.width, rect.size.height};
        return rect.size.width > 0 && rect.size.height > 0;
    }
}

bool capstudio_cursor_sample(CursorSample *sample) {
    CGEventRef event = CGEventCreate(NULL);
    if (!event) return false;
    CGPoint location = CGEventGetLocation(event);
    CFRelease(event);
    uint32_t buttons = 0;
    for (uint32_t i = 0; i < 3; i++) {
        if (CGEventSourceButtonState(kCGEventSourceStateCombinedSessionState, i)) buttons |= 1u << i;
    }
    *sample = (CursorSample){location.x, location.y, buttons, true};
    return true;
}

@interface CapStudioAudioCapture : NSObject <SCStreamOutput>
@property SCStream *stream;
@property dispatch_queue_t queue;
@property NSArray<NSURL *> *paths;
@property NSMutableDictionary<NSNumber *, AVAudioFile *> *files;
@property NSMutableDictionary<NSNumber *, NSNumber *> *times;
@property NSMutableDictionary<NSNumber *, NSError *> *failures;
@end

@implementation CapStudioAudioCapture
- (void)stream:(SCStream *)stream didOutputSampleBuffer:(CMSampleBufferRef)buffer ofType:(SCStreamOutputType)type {
    if (type != SCStreamOutputTypeAudio && type != SCStreamOutputTypeMicrophone) return;
    @autoreleasepool {
        if (!CMSampleBufferIsValid(buffer) || !CMSampleBufferDataIsReady(buffer)) return;
        NSNumber *key = @(type == SCStreamOutputTypeAudio ? 0 : 1);
        if (self.failures[key]) return;
        CMAudioFormatDescriptionRef description = CMSampleBufferGetFormatDescription(buffer);
        const AudioStreamBasicDescription *asbd = description ? CMAudioFormatDescriptionGetStreamBasicDescription(description) : NULL;
        if (!asbd || asbd->mFormatID != kAudioFormatLinearPCM) return;
        AVAudioFormat *format = [[AVAudioFormat alloc] initWithStreamDescription:asbd];
        CMItemCount count = CMSampleBufferGetNumSamples(buffer);
        if (!format || count <= 0 || count > 192000) return;
        AVAudioPCMBuffer *pcm = [[AVAudioPCMBuffer alloc] initWithPCMFormat:format frameCapacity:(AVAudioFrameCount)count];
        if (!pcm) return;
        pcm.frameLength = (AVAudioFrameCount)count;
        if (CMSampleBufferCopyPCMDataIntoAudioBufferList(buffer, 0, (int32_t)count, pcm.mutableAudioBufferList) != noErr) return;
        NSError *error;
        AVAudioFile *file = self.files[key];
        if (!file) {
            file = [[AVAudioFile alloc] initForWriting:self.paths[key.unsignedIntegerValue]
                settings:format.settings commonFormat:format.commonFormat interleaved:format.isInterleaved error:&error];
            if (file) {
                self.files[key] = file;
                CMTime pts = CMSampleBufferGetPresentationTimeStamp(buffer);
                int64_t ns = CMTimeConvertScale(pts, 1000000000, kCMTimeRoundingMethod_RoundTowardZero).value;
                self.times[key] = @(CMTIME_IS_NUMERIC(pts) && ns > 0 ? (uint64_t)ns : capstudio_clock_ns());
            }
        }
        if (!file || ![file writeFromBuffer:pcm error:&error]) {
            self.failures[key] = error ?: [NSError errorWithDomain:@"CapStudioAudio" code:1 userInfo:nil];
        }
    }
}
@end

static bool wait_for(dispatch_semaphore_t signal) {
    return dispatch_semaphore_wait(signal, dispatch_time(DISPATCH_TIME_NOW, 10 * NSEC_PER_SEC)) == 0;
}

void *capstudio_start_audio(const char *systemPath, const char *micPath, bool system, bool mic, char **message) {
    @autoreleasepool {
        NSProcessInfo *info = NSProcessInfo.processInfo;
        if (![info isOperatingSystemAtLeastVersion:(NSOperatingSystemVersion){13,0,0}] ||
            (mic && ![info isOperatingSystemAtLeastVersion:(NSOperatingSystemVersion){15,0,0}])) {
            *message = strdup("System audio requires macOS 13 or later; microphone capture requires macOS 15 or later.");
            return NULL;
        }
        if (mic) {
            AVAuthorizationStatus status = [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio];
            if (status == AVAuthorizationStatusNotDetermined) {
                __block BOOL allowed = NO;
                dispatch_semaphore_t answered = dispatch_semaphore_create(0);
                [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio completionHandler:^(BOOL granted) {
                    allowed = granted;
                    dispatch_semaphore_signal(answered);
                }];
                if (dispatch_semaphore_wait(answered, dispatch_time(DISPATCH_TIME_NOW, 60 * NSEC_PER_SEC)) != 0 || !allowed) {
                    *message = strdup("Allow CapStudio to use the microphone in System Settings.");
                    return NULL;
                }
            } else if (status != AVAuthorizationStatusAuthorized) {
                *message = strdup("Allow CapStudio to use the microphone in System Settings.");
                return NULL;
            }
        }

        __block SCDisplay *primary;
        __block NSError *lookupError;
        dispatch_semaphore_t ready = dispatch_semaphore_create(0);
        [SCShareableContent getShareableContentExcludingDesktopWindows:NO onScreenWindowsOnly:NO
            completionHandler:^(SCShareableContent *content, NSError *error) {
                lookupError = error;
                primary = content.displays.firstObject;
                dispatch_semaphore_signal(ready);
            }];
        if (!wait_for(ready) || !primary) {
            *message = strdup((lookupError.localizedDescription ?: @"No display available for audio capture.").UTF8String);
            return NULL;
        }
        SCContentFilter *filter = [[SCContentFilter alloc] initWithDisplay:primary excludingWindows:@[]];
        SCStreamConfiguration *config = [SCStreamConfiguration new];
        config.width = config.height = 32;
        config.minimumFrameInterval = CMTimeMake(1, 1);
        config.showsCursor = NO;
        config.capturesAudio = system;
        config.sampleRate = 48000;
        config.channelCount = 2;
        if (mic) config.captureMicrophone = YES;
        CapStudioAudioCapture *capture = [CapStudioAudioCapture new];
        capture.queue = dispatch_queue_create("com.chojema.capstudio.audio", DISPATCH_QUEUE_SERIAL);
        capture.files = [NSMutableDictionary dictionary];
        capture.times = [NSMutableDictionary dictionary];
        capture.failures = [NSMutableDictionary dictionary];
        capture.paths = @[
            [NSURL fileURLWithFileSystemRepresentation:systemPath isDirectory:NO relativeToURL:nil],
            [NSURL fileURLWithFileSystemRepresentation:micPath isDirectory:NO relativeToURL:nil]];
        capture.stream = [[SCStream alloc] initWithFilter:filter configuration:config delegate:nil];
        NSError *error;
        if ((system && ![capture.stream addStreamOutput:capture type:SCStreamOutputTypeAudio sampleHandlerQueue:capture.queue error:&error])
            || (mic && ![capture.stream addStreamOutput:capture type:SCStreamOutputTypeMicrophone sampleHandlerQueue:capture.queue error:&error])) {
            *message = strdup((error.localizedDescription ?: @"Could not configure audio capture.").UTF8String);
            return NULL;
        }
        __block NSError *startup;
        dispatch_semaphore_t started = dispatch_semaphore_create(0);
        [capture.stream startCaptureWithCompletionHandler:^(NSError *error) {
            startup = error;
            dispatch_semaphore_signal(started);
        }];
        if (!wait_for(started) || startup) {
            [capture.stream stopCaptureWithCompletionHandler:nil];
            *message = strdup((startup.localizedDescription ?: @"Audio capture did not start.").UTF8String);
            return NULL;
        }
        return (__bridge_retained void *)capture;
    }
}

char *capstudio_stop_audio(void *handle, uint64_t *times) {
    @autoreleasepool {
        CapStudioAudioCapture *capture = (__bridge_transfer CapStudioAudioCapture *)handle;
        __block NSError *problem;
        dispatch_semaphore_t stopped = dispatch_semaphore_create(0);
        [capture.stream stopCaptureWithCompletionHandler:^(NSError *error) {
            problem = error;
            dispatch_semaphore_signal(stopped);
        }];
        bool finished = wait_for(stopped);
        __block NSString *detail;
        dispatch_sync(capture.queue, ^{
            times[0] = capture.times[@0].unsignedLongLongValue;
            times[1] = capture.times[@1].unsignedLongLongValue;
            detail = capture.failures.allValues.firstObject.localizedDescription;
            [capture.files removeAllObjects];
        });
        capture.stream = nil;
        detail = detail ?: problem.localizedDescription;
        if (!finished && !detail) detail = @"Audio capture did not finish.";
        return detail ? strdup(detail.UTF8String) : NULL;
    }
}
