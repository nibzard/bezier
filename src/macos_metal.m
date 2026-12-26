#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>
#include <dispatch/dispatch.h>
#include <fcntl.h>
#include <mach/mach.h>
#include <math.h>
#include <signal.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

typedef struct {
    float x;
    float y;
} Point2C;

typedef struct {
    uint32_t offset;
    uint32_t count;
    float r, g, b, a;
    float width;
    uint8_t closed;
    uint8_t glow;
    uint8_t _pad0;
    uint8_t _pad1;
} StrokeC;

typedef struct {
    const Point2C *points;
    size_t points_len;
    const StrokeC *strokes;
    size_t strokes_len;
} FrameViewC;

typedef struct {
    float pos[2];     // NDC [-1, 1]
    float u;          // signed cross-ribbon coord [-1, 1]
    float glow_mix;   // 0.0 = sharp only, 1.0 = core + soft halo
    float color[4];   // RGBA
} MetalVert;

typedef void (*StepCallback)(
    void *ctx,
    float dt,
    float width,
    float height,
    float cpu_load,
    FrameViewC *out_frame
);
typedef bool (*ToggleCallback)(void *ctx);
typedef void (*ModeCallback)(void *ctx, int32_t delta_or_index, bool absolute);
typedef bool (*FocusCallback)(void *ctx, bool focused);

static NSString *const kRibbonShaderSource = @
    "#include <metal_stdlib>\n"
    "using namespace metal;\n"
    "struct Vin {\n"
    "    float2 pos [[attribute(0)]];\n"
    "    float u [[attribute(1)]];\n"
    "    float glow_mix [[attribute(2)]];\n"
    "    float4 color [[attribute(3)]];\n"
    "};\n"
    "struct Vout {\n"
    "    float4 pos [[position]];\n"
    "    float u;\n"
    "    float glow_mix;\n"
    "    float4 color;\n"
    "};\n"
    "vertex Vout vs_main(Vin in [[stage_in]]) {\n"
    "    Vout o;\n"
    "    o.pos = float4(in.pos, 0.0, 1.0);\n"
    "    o.u = in.u;\n"
    "    o.glow_mix = in.glow_mix;\n"
    "    o.color = in.color;\n"
    "    return o;\n"
    "}\n"
    "fragment float4 fs_main(Vout in [[stage_in]]) {\n"
    "    float d = abs(in.u);\n"
    "    float core = smoothstep(0.42, 0.10, d);\n"
    "    float halo = exp(-d * d * 5.0) * 0.36 * in.glow_mix;\n"
    "    float k = saturate(core + halo) * in.color.a;\n"
    "    return float4(in.color.rgb * k, 1.0);\n"
    "}\n";

static double monotonic_seconds(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec + (double)ts.tv_nsec * 1e-9;
}

static void bezier_request_stop(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        [NSApp stop:nil];
        NSEvent *wake = [NSEvent otherEventWithType:NSEventTypeApplicationDefined
                                           location:NSZeroPoint
                                      modifierFlags:0
                                          timestamp:0
                                       windowNumber:0
                                            context:nil
                                            subtype:0
                                              data1:0
                                              data2:0];
        [NSApp postEvent:wake atStart:YES];
    });
}

// --- Lightweight 1 Hz Mach CPU sampler ---

typedef struct {
    uint64_t prev_active;
    uint64_t prev_total;
    bool initialized;
    float smoothed_load; // 0.0 .. 1.0
} CpuSampler;

static float cpu_sampler_poll(CpuSampler *s) {
    host_cpu_load_info_data_t info;
    mach_msg_type_number_t count = HOST_CPU_LOAD_INFO_COUNT;
    if (host_statistics(mach_host_self(), HOST_CPU_LOAD_INFO, (host_info_t)&info, &count) != KERN_SUCCESS) {
        return s->smoothed_load;
    }
    uint64_t user = info.cpu_ticks[CPU_STATE_USER];
    uint64_t sys = info.cpu_ticks[CPU_STATE_SYSTEM];
    uint64_t nice = info.cpu_ticks[CPU_STATE_NICE];
    uint64_t idle = info.cpu_ticks[CPU_STATE_IDLE];
    uint64_t active = user + sys + nice;
    uint64_t total = active + idle;

    if (s->initialized && total > s->prev_total) {
        uint64_t d_active = active - s->prev_active;
        uint64_t d_total = total - s->prev_total;
        float instant = (float)((double)d_active / (double)d_total);
        if (instant < 0.0f) instant = 0.0f;
        if (instant > 1.0f) instant = 1.0f;
        s->smoothed_load = s->smoothed_load * 0.65f + instant * 0.35f;
    }
    s->prev_active = active;
    s->prev_total = total;
    s->initialized = true;
    return s->smoothed_load;
}

static size_t read_agent_note(char *buf, size_t cap) {
    if (cap < 2) return 0;
    int fd = open("/tmp/bezier-screensaver.note", O_RDONLY);
    if (fd < 0) return 0;
    ssize_t n = read(fd, buf, cap - 1);
    close(fd);
    if (n <= 0) return 0;
    size_t len = (size_t)n;
    // Strip trailing newlines/spaces and keep single line.
    for (size_t i = 0; i < len; i++) {
        if (buf[i] == '\n' || buf[i] == '\r') {
            len = i;
            break;
        }
    }
    while (len > 0 && (buf[len - 1] == ' ' || buf[len - 1] == '\t')) {
        len--;
    }
    buf[len] = '\0';
    return len;
}

@interface BezierMetalView : NSView <CALayerDelegate>
@property(nonatomic, strong) id<MTLDevice> device;
@property(nonatomic, strong) id<MTLCommandQueue> queue;
@property(nonatomic, strong) id<MTLRenderPipelineState> pipeline;
@property(nonatomic, strong) id<MTLBuffer> vbuf;
@property(nonatomic, assign) size_t vbufCapVerts;
@property(nonatomic, assign) CGFloat targetScale;
@property(nonatomic, strong) CATextLayer *hudLayer;
- (BOOL)setupMetal;
- (void)setBackingScale:(CGFloat)scale;
- (void)renderFrame:(const FrameViewC *)frame;
- (void)updateHudVisible:(BOOL)visible elapsed:(double)elapsed cpuLoad:(float)cpuLoad;
@end

@implementation BezierMetalView

- (CALayer *)makeBackingLayer {
    CAMetalLayer *layer = [CAMetalLayer layer];
    layer.opaque = YES;
    layer.pixelFormat = MTLPixelFormatBGRA8Unorm;
    layer.framebufferOnly = YES;
    layer.backgroundColor = CGColorGetConstantColor(kCGColorBlack);
    return layer;
}

- (instancetype)initWithFrame:(NSRect)frameRect {
    self = [super initWithFrame:frameRect];
    if (self) {
        self.wantsLayer = YES;
        self.layerContentsRedrawPolicy = NSViewLayerContentsRedrawNever;
        _targetScale = 1.0;

        CATextLayer *hud = [CATextLayer layer];
        hud.hidden = YES;
        hud.font = (__bridge CFTypeRef)[NSFont monospacedSystemFontOfSize:12.0 weight:NSFontWeightRegular];
        hud.fontSize = 12.0;
        hud.foregroundColor = [[NSColor colorWithWhite:1.0 alpha:0.34] CGColor];
        hud.alignmentMode = kCAAlignmentLeft;
        hud.truncationMode = kCATruncationEnd;
        hud.contentsScale = 2.0;
        hud.actions = @{@"position": [NSNull null], @"bounds": [NSNull null], @"hidden": [NSNull null], @"string": [NSNull null]};
        [self.layer addSublayer:hud];
        _hudLayer = hud;
    }
    return self;
}

- (BOOL)isOpaque {
    return YES;
}

- (BOOL)layer:(CALayer *)layer shouldInheritContentsScale:(CGFloat)newScale fromWindow:(NSWindow *)window {
    (void)layer;
    (void)newScale;
    (void)window;
    return NO;
}

- (BOOL)setupMetal {
    id<MTLDevice> dev = MTLCreateSystemDefaultDevice();
    if (!dev) {
        return NO;
    }
    self.device = dev;
    self.queue = [dev newCommandQueue];

    CAMetalLayer *metalLayer = (CAMetalLayer *)self.layer;
    metalLayer.device = dev;
    metalLayer.pixelFormat = MTLPixelFormatBGRA8Unorm;
    metalLayer.framebufferOnly = YES;
    metalLayer.maximumDrawableCount = 2;

    NSError *err = nil;
    id<MTLLibrary> lib = [dev newLibraryWithSource:kRibbonShaderSource options:nil error:&err];
    if (!lib) {
        return NO;
    }

    MTLVertexDescriptor *vd = [MTLVertexDescriptor vertexDescriptor];
    vd.attributes[0].format = MTLVertexFormatFloat2;
    vd.attributes[0].offset = offsetof(MetalVert, pos);
    vd.attributes[0].bufferIndex = 0;

    vd.attributes[1].format = MTLVertexFormatFloat;
    vd.attributes[1].offset = offsetof(MetalVert, u);
    vd.attributes[1].bufferIndex = 0;

    vd.attributes[2].format = MTLVertexFormatFloat;
    vd.attributes[2].offset = offsetof(MetalVert, glow_mix);
    vd.attributes[2].bufferIndex = 0;

    vd.attributes[3].format = MTLVertexFormatFloat4;
    vd.attributes[3].offset = offsetof(MetalVert, color);
    vd.attributes[3].bufferIndex = 0;

    vd.layouts[0].stride = sizeof(MetalVert);

    MTLRenderPipelineDescriptor *pd = [[MTLRenderPipelineDescriptor alloc] init];
    pd.vertexFunction = [lib newFunctionWithName:@"vs_main"];
    pd.fragmentFunction = [lib newFunctionWithName:@"fs_main"];
    pd.vertexDescriptor = vd;
    pd.colorAttachments[0].pixelFormat = MTLPixelFormatBGRA8Unorm;
    pd.colorAttachments[0].blendingEnabled = YES;
    pd.colorAttachments[0].rgbBlendOperation = MTLBlendOperationAdd;
    pd.colorAttachments[0].sourceRGBBlendFactor = MTLBlendFactorOne;
    pd.colorAttachments[0].destinationRGBBlendFactor = MTLBlendFactorOneMinusSourceColor;
    pd.colorAttachments[0].alphaBlendOperation = MTLBlendOperationAdd;
    pd.colorAttachments[0].sourceAlphaBlendFactor = MTLBlendFactorOne;
    pd.colorAttachments[0].destinationAlphaBlendFactor = MTLBlendFactorZero;

    self.pipeline = [dev newRenderPipelineStateWithDescriptor:pd error:&err];
    if (!self.pipeline) {
        return NO;
    }

    self.vbufCapVerts = 65536;
    self.vbuf = [dev newBufferWithLength:self.vbufCapVerts * sizeof(MetalVert)
                                 options:MTLResourceStorageModeShared];
    return self.vbuf != nil;
}

- (void)updateDrawableSize {
    CAMetalLayer *metalLayer = (CAMetalLayer *)self.layer;
    if (!metalLayer) return;
    CGSize sz = self.bounds.size;
    CGFloat sc = self.targetScale >= 1.0 ? self.targetScale : 1.0;
    metalLayer.contentsScale = sc;
    if (self.hudLayer) {
        self.hudLayer.contentsScale = sc;
    }
    CGSize px = CGSizeMake(fmax(1.0, floor(sz.width * sc)), fmax(1.0, floor(sz.height * sc)));
    if (metalLayer.drawableSize.width != px.width || metalLayer.drawableSize.height != px.height) {
        metalLayer.drawableSize = px;
    }
}

- (void)setBackingScale:(CGFloat)scale {
    self.targetScale = scale >= 1.0 ? scale : 1.0;
    [self updateDrawableSize];
}

- (void)setFrameSize:(NSSize)newSize {
    [super setFrameSize:newSize];
    [self updateDrawableSize];
}

- (void)updateHudVisible:(BOOL)visible elapsed:(double)elapsed cpuLoad:(float)cpuLoad {
    if (!self.hudLayer) return;
    if (!visible) {
        self.hudLayer.hidden = YES;
        return;
    }

    unsigned long secs = (unsigned long)(elapsed > 0.0 ? elapsed : 0.0);
    unsigned long hrs = secs / 3600;
    unsigned long mins = (secs % 3600) / 60;
    int cpuPct = (int)(cpuLoad * 100.0f + 0.5f);
    if (cpuPct < 0) cpuPct = 0;
    if (cpuPct > 100) cpuPct = 100;

    char note[128];
    size_t noteLen = read_agent_note(note, sizeof(note));
    char line[256];
    if (noteLen > 0) {
        snprintf(line, sizeof(line), "awake %02luh %02lum  ·  cpu %d%%  ·  %s", hrs, mins, cpuPct, note);
    } else {
        snprintf(line, sizeof(line), "awake %02luh %02lum  ·  cpu %d%%", hrs, mins, cpuPct);
    }

    CGSize sz = self.bounds.size;
    CGFloat hudW = fmin(680.0, fmax(220.0, sz.width - 80.0));
    CGFloat maxX = fmax(28.0, sz.width - hudW - 28.0);
    // Gentle drift prevents static pixels even when visible for long stretches.
    CGFloat x = 28.0 + (maxX - 28.0) * (0.5 + 0.5 * sin(elapsed * 0.043));
    CGFloat y = 20.0 + 26.0 * (0.5 + 0.5 * sin(elapsed * 0.029));

    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    self.hudLayer.hidden = NO;
    self.hudLayer.string = [NSString stringWithUTF8String:line];
    self.hudLayer.frame = CGRectMake(floor(x), floor(y), hudW, 20.0);
    [CATransaction commit];
}

- (void)ensureVertCapacity:(size_t)needed {
    if (needed <= self.vbufCapVerts) {
        return;
    }
    size_t next = self.vbufCapVerts ? self.vbufCapVerts : 16384;
    while (next < needed) {
        next *= 2;
    }
    self.vbuf = [self.device newBufferWithLength:next * sizeof(MetalVert)
                                         options:MTLResourceStorageModeShared];
    self.vbufCapVerts = self.vbuf ? next : 0;
}

- (void)renderFrame:(const FrameViewC *)frame {
    if (!self.pipeline || !self.queue || !frame) {
        return;
    }
    [self updateDrawableSize];

    CAMetalLayer *metalLayer = (CAMetalLayer *)self.layer;
    @autoreleasepool {
        id<CAMetalDrawable> drawable = [metalLayer nextDrawable];
        if (!drawable) {
            return;
        }

        CGSize bounds = self.bounds.size;
        float w = (float)fmax(1.0, bounds.width);
        float h = (float)fmax(1.0, bounds.height);
        float invW = 2.0f / w;
        float invH = 2.0f / h;

        size_t totalSegs = 0;
        for (size_t i = 0; i < frame->strokes_len; i++) {
            uint32_t c = frame->strokes[i].count;
            if (c >= 2) {
                totalSegs += (size_t)(frame->strokes[i].closed ? c : (c - 1));
            }
        }
        size_t maxVerts = totalSegs * 6;
        [self ensureVertCapacity:maxVerts];

        MetalVert *dst = self.vbuf ? (MetalVert *)self.vbuf.contents : NULL;
        size_t vcount = 0;

        if (dst && maxVerts > 0 && frame->points) {
            for (size_t i = 0; i < frame->strokes_len; i++) {
                const StrokeC *st = &frame->strokes[i];
                if (st->count < 2 || (size_t)st->offset + (size_t)st->count > frame->points_len) {
                    continue;
                }
                const Point2C *pts = &frame->points[st->offset];
                uint32_t n = st->count;
                uint32_t segs = st->closed ? n : (n - 1);
                float glowMix = st->glow ? 1.0f : 0.0f;
                float hw = st->width * (st->glow ? 2.4f : 1.15f);

                for (uint32_t s = 0; s < segs; s++) {
                    Point2C p0 = pts[s];
                    Point2C p1 = pts[(s + 1) % n];

                    float x0 = p0.x * w;
                    float y0 = p0.y * h;
                    float x1 = p1.x * w;
                    float y1 = p1.y * h;

                    float dx = x1 - x0;
                    float dy = y1 - y0;
                    float len = hypotf(dx, dy);
                    if (len < 1e-4f) {
                        continue;
                    }
                    float nx = (-dy / len) * hw;
                    float ny = (dx / len) * hw;

                    float tx = (dx / len) * (st->width * 0.35f);
                    float ty = (dy / len) * (st->width * 0.35f);
                    x0 -= tx;
                    y0 -= ty;
                    x1 += tx;
                    y1 += ty;

                    float ax0 = (x0 - nx) * invW - 1.0f, ay0 = (y0 - ny) * invH - 1.0f;
                    float ax1 = (x0 + nx) * invW - 1.0f, ay1 = (y0 + ny) * invH - 1.0f;
                    float bx0 = (x1 - nx) * invW - 1.0f, by0 = (y1 - ny) * invH - 1.0f;
                    float bx1 = (x1 + nx) * invW - 1.0f, by1 = (y1 + ny) * invH - 1.0f;

                    MetalVert a0 = {{ax0, ay0}, -1.0f, glowMix, {st->r, st->g, st->b, st->a}};
                    MetalVert a1 = {{ax1, ay1},  1.0f, glowMix, {st->r, st->g, st->b, st->a}};
                    MetalVert b0 = {{bx0, by0}, -1.0f, glowMix, {st->r, st->g, st->b, st->a}};
                    MetalVert b1 = {{bx1, by1},  1.0f, glowMix, {st->r, st->g, st->b, st->a}};

                    dst[vcount++] = a0;
                    dst[vcount++] = a1;
                    dst[vcount++] = b0;
                    dst[vcount++] = b0;
                    dst[vcount++] = a1;
                    dst[vcount++] = b1;
                }
            }
        }

        MTLRenderPassDescriptor *rpd = [MTLRenderPassDescriptor renderPassDescriptor];
        rpd.colorAttachments[0].texture = drawable.texture;
        rpd.colorAttachments[0].loadAction = MTLLoadActionClear;
        rpd.colorAttachments[0].storeAction = MTLStoreActionStore;
        rpd.colorAttachments[0].clearColor = MTLClearColorMake(0.0, 0.0, 0.0, 1.0);

        id<MTLCommandBuffer> cmd = [self.queue commandBuffer];
        id<MTLRenderCommandEncoder> enc = [cmd renderCommandEncoderWithDescriptor:rpd];
        if (vcount > 0 && self.vbuf) {
            [enc setRenderPipelineState:self.pipeline];
            [enc setVertexBuffer:self.vbuf offset:0 atIndex:0];
            [enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:vcount];
        }
        [enc endEncoding];
        [cmd presentDrawable:drawable];
        [cmd commit];
    }
}

@end

@interface BezierAppDelegate : NSObject <NSApplicationDelegate>
@property(nonatomic, strong) NSWindow *window;
@property(nonatomic, strong) BezierMetalView *view;
@property(nonatomic, strong) NSTimer *timer;
@property(nonatomic, assign) double activeInterval;
@property(nonatomic, assign) double dimInterval;
@property(nonatomic, assign) BOOL isDimmed;
@property(nonatomic, assign) BOOL lowMemAlways;
@property(nonatomic, assign) BOOL hudEnabled;
@property(nonatomic, assign) double maxDurationSecs;
@property(nonatomic, assign) double startedAt;
@property(nonatomic, assign) double lastTick;
@property(nonatomic, assign) double lastTelemetry;
@property(nonatomic, assign) BOOL cursorHidden;
@property(nonatomic, assign) void *cbCtx;
@property(nonatomic, assign) StepCallback onStep;
@property(nonatomic, assign) ToggleCallback onToggleBacklight;
@property(nonatomic, assign) ModeCallback onModeChange;
@property(nonatomic, assign) FocusCallback onFocusChange;
- (void)applyDimState:(BOOL)dimmed;
- (void)toggleHud;
@end

@interface BezierWindow : NSWindow
@property(nonatomic, weak) BezierAppDelegate *appDelegate;
@end

@implementation BezierWindow

- (BOOL)canBecomeKeyWindow {
    return YES;
}

- (BOOL)canBecomeMainWindow {
    return YES;
}

- (void)keyDown:(NSEvent *)event {
    unsigned short keyCode = event.keyCode;
    NSString *chars = event.charactersIgnoringModifiers;
    NSEventModifierFlags mods = event.modifierFlags & NSEventModifierFlagDeviceIndependentFlagsMask;
    BezierAppDelegate *del = self.appDelegate;

    if (keyCode == 53) {
        bezier_request_stop();
        return;
    }
    if (keyCode == 48 || keyCode == 124) {
        if (del && del.onModeChange) {
            int32_t delta = (mods & NSEventModifierFlagShift) ? -1 : 1;
            del.onModeChange(del.cbCtx, delta, false);
        }
        return;
    }
    if (keyCode == 123) {
        if (del && del.onModeChange) {
            del.onModeChange(del.cbCtx, -1, false);
        }
        return;
    }

    if (chars.length > 0) {
        unichar ch = [chars characterAtIndex:0];
        if (ch == 'q' || ch == 'Q') {
            bezier_request_stop();
            return;
        }
        if ((mods & NSEventModifierFlagControl) && (ch == 'c' || ch == 'C')) {
            bezier_request_stop();
            return;
        }
        if (keyCode == 49 || ch == 'b' || ch == 'B') {
            if (del && del.onToggleBacklight) {
                bool nowDimmed = del.onToggleBacklight(del.cbCtx);
                [del applyDimState:nowDimmed ? YES : NO];
            }
            return;
        }
        if (ch == 'h' || ch == 'H') {
            if (del) {
                [del toggleHud];
            }
            return;
        }
        if (ch == 'm' || ch == 'M') {
            if (del && del.onModeChange) {
                del.onModeChange(del.cbCtx, 1, false);
            }
            return;
        }
        if (ch >= '1' && ch <= '7') {
            if (del && del.onModeChange) {
                del.onModeChange(del.cbCtx, (int32_t)(ch - '1'), true);
            }
            return;
        }
    }
}

@end

@implementation BezierAppDelegate {
    dispatch_source_t _sigInt;
    dispatch_source_t _sigTerm;
    dispatch_source_t _sigHup;
    dispatch_source_t _deadlineTimer;
    CpuSampler _cpu;
}

- (void)setCursorHiddenState:(BOOL)hide {
    if (hide && !self.cursorHidden) {
        [NSCursor hide];
        self.cursorHidden = YES;
    } else if (!hide && self.cursorHidden) {
        [NSCursor unhide];
        self.cursorHidden = NO;
    }
}

- (double)currentInterval {
    return self.isDimmed ? self.dimInterval : self.activeInterval;
}

- (CGFloat)targetBackingScale {
    if (self.isDimmed || self.lowMemAlways) {
        return 1.0;
    }
    CGFloat screenScale = self.window.screen ? self.window.screen.backingScaleFactor : 2.0;
    return screenScale >= 1.0 ? screenScale : 1.0;
}

- (void)startTimer {
    [self stopTimer];
    double interval = [self currentInterval];
    self.lastTick = monotonic_seconds();
    self.timer = [NSTimer scheduledTimerWithTimeInterval:interval
                                                  target:self
                                                selector:@selector(tick:)
                                                userInfo:nil
                                                 repeats:YES];
    self.timer.tolerance = interval * 0.3;
}

- (void)stopTimer {
    if (self.timer) {
        [self.timer invalidate];
        self.timer = nil;
    }
}

- (void)refreshHudNow {
    double now = monotonic_seconds();
    BOOL show = self.hudEnabled && !self.isDimmed;
    [self.view updateHudVisible:show elapsed:(now - self.startedAt) cpuLoad:_cpu.smoothed_load];
}

- (void)applyDimState:(BOOL)dimmed {
    BOOL changed = (self.isDimmed != dimmed);
    self.isDimmed = dimmed;
    [self.view setBackingScale:[self targetBackingScale]];
    [self refreshHudNow];
    if (changed && self.timer) {
        [self startTimer];
        [self tick:nil];
    }
}

- (void)toggleHud {
    self.hudEnabled = !self.hudEnabled;
    [self refreshHudNow];
}

- (void)fitToScreen {
    NSScreen *screen = [NSScreen mainScreen];
    if (!screen) {
        NSArray<NSScreen *> *screens = [NSScreen screens];
        screen = screens.count > 0 ? screens[0] : nil;
    }
    if (screen && self.window) {
        [self.window setFrame:screen.frame display:YES];
        [self.view setBackingScale:[self targetBackingScale]];
    }
}

- (void)tick:(NSTimer *)timer {
    (void)timer;
    double now = monotonic_seconds();
    float dt = (float)(now - self.lastTick);
    self.lastTick = now;

    // Poll Mach CPU stats & update whisper HUD at ~1 Hz.
    if (now - self.lastTelemetry >= 1.0 || !_cpu.initialized) {
        self.lastTelemetry = now;
        cpu_sampler_poll(&_cpu);
        [self refreshHudNow];
    }

    if (self.onStep && self.view) {
        CGRect b = self.view.bounds;
        FrameViewC frame = {0};
        self.onStep(self.cbCtx, dt, (float)b.size.width, (float)b.size.height, _cpu.smoothed_load, &frame);
        [self.view renderFrame:&frame];
    }
}

- (dispatch_source_t)watchSignal:(int)sig {
    signal(sig, SIG_IGN);
    dispatch_source_t src = dispatch_source_create(DISPATCH_SOURCE_TYPE_SIGNAL, (uintptr_t)sig, 0, dispatch_get_main_queue());
    dispatch_source_set_event_handler(src, ^{
        bezier_request_stop();
    });
    dispatch_resume(src);
    return src;
}

- (void)applicationDidFinishLaunching:(NSNotification *)notification {
    (void)notification;

    self.startedAt = monotonic_seconds();
    self.lastTelemetry = 0.0;
    memset(&_cpu, 0, sizeof(_cpu));
    cpu_sampler_poll(&_cpu);

    _sigInt = [self watchSignal:SIGINT];
    _sigTerm = [self watchSignal:SIGTERM];
    _sigHup = [self watchSignal:SIGHUP];

    if (self.maxDurationSecs > 0.0) {
        _deadlineTimer = dispatch_source_create(DISPATCH_SOURCE_TYPE_TIMER, 0, 0, dispatch_get_main_queue());
        uint64_t ns = (uint64_t)(self.maxDurationSecs * (double)NSEC_PER_SEC);
        dispatch_source_set_timer(_deadlineTimer, dispatch_time(DISPATCH_TIME_NOW, (int64_t)ns), DISPATCH_TIME_FOREVER, NSEC_PER_SEC);
        dispatch_source_set_event_handler(_deadlineTimer, ^{
            bezier_request_stop();
        });
        dispatch_resume(_deadlineTimer);
    }

    NSScreen *screen = [NSScreen mainScreen];
    if (!screen) {
        NSArray<NSScreen *> *screens = [NSScreen screens];
        screen = screens.count > 0 ? screens[0] : nil;
    }
    NSRect frame = screen ? screen.frame : NSMakeRect(0, 0, 1440, 900);

    [NSApp setPresentationOptions:NSApplicationPresentationHideDock | NSApplicationPresentationHideMenuBar];

    BezierWindow *win = [[BezierWindow alloc] initWithContentRect:frame
                                                        styleMask:NSWindowStyleMaskBorderless
                                                          backing:NSBackingStoreBuffered
                                                            defer:NO];
    win.appDelegate = self;
    win.backgroundColor = [NSColor blackColor];
    win.opaque = YES;
    win.hasShadow = NO;
    win.level = NSNormalWindowLevel;
    win.colorSpace = [NSColorSpace sRGBColorSpace];
    self.window = win;

    self.view = [[BezierMetalView alloc] initWithFrame:NSMakeRect(0, 0, frame.size.width, frame.size.height)];
    self.view.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    self.window.contentView = self.view;
    [self.view setBackingScale:[self targetBackingScale]];

    if (![self.view setupMetal]) {
        bezier_request_stop();
        return;
    }

    [self.window makeKeyAndOrderFront:nil];
    [self.window setFrame:frame display:YES];

#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
    [NSApp activateIgnoringOtherApps:YES];
#pragma clang diagnostic pop

    [self setCursorHiddenState:YES];
    [self refreshHudNow];
    [self tick:nil];
    [self startTimer];
}

- (void)applicationDidBecomeActive:(NSNotification *)notification {
    (void)notification;
    [NSApp setPresentationOptions:NSApplicationPresentationHideDock | NSApplicationPresentationHideMenuBar];
    [self fitToScreen];
    [self.window makeKeyAndOrderFront:nil];
    [self setCursorHiddenState:YES];
    if (self.onFocusChange) {
        bool nowDimmed = self.onFocusChange(self.cbCtx, true);
        self.isDimmed = nowDimmed ? YES : NO;
        [self.view setBackingScale:[self targetBackingScale]];
    }
    [self refreshHudNow];
    [self tick:nil];
    [self startTimer];
}

- (void)applicationDidResignActive:(NSNotification *)notification {
    (void)notification;
    [self stopTimer];
    [self setCursorHiddenState:NO];
    if (self.onFocusChange) {
        (void)self.onFocusChange(self.cbCtx, false);
    }
}

- (void)applicationDidChangeScreenParameters:(NSNotification *)notification {
    (void)notification;
    [self fitToScreen];
}

- (void)cleanup {
    [self stopTimer];
    [self setCursorHiddenState:NO];
    [NSApp setPresentationOptions:NSApplicationPresentationDefault];
    [self.window orderOut:nil];
    if (_sigInt) dispatch_source_cancel(_sigInt);
    if (_sigTerm) dispatch_source_cancel(_sigTerm);
    if (_sigHup) dispatch_source_cancel(_sigHup);
    if (_deadlineTimer) dispatch_source_cancel(_deadlineTimer);
}

@end

void bezier_app_run(
    uint32_t fps,
    uint32_t dim_fps,
    bool initially_dimmed,
    bool low_mem_always,
    bool hud_enabled,
    uint32_t max_duration_secs,
    void *ctx,
    StepCallback on_step,
    ToggleCallback on_toggle_backlight,
    ModeCallback on_mode_change,
    FocusCallback on_focus_change
) {
    @autoreleasepool {
        NSApplication *app = [NSApplication sharedApplication];
        [app setActivationPolicy:NSApplicationActivationPolicyRegular];

        BezierAppDelegate *delegate = [[BezierAppDelegate alloc] init];
        delegate.activeInterval = 1.0 / (double)(fps > 0 ? fps : 24);
        delegate.dimInterval = 1.0 / (double)(dim_fps > 0 ? dim_fps : 2);
        delegate.isDimmed = initially_dimmed ? YES : NO;
        delegate.lowMemAlways = low_mem_always ? YES : NO;
        delegate.hudEnabled = hud_enabled ? YES : NO;
        delegate.maxDurationSecs = (double)max_duration_secs;
        delegate.cbCtx = ctx;
        delegate.onStep = on_step;
        delegate.onToggleBacklight = on_toggle_backlight;
        delegate.onModeChange = on_mode_change;
        delegate.onFocusChange = on_focus_change;

        [app setDelegate:delegate];
        [app run];
        [delegate cleanup];
    }
}

bool bezier_activate_pid(int32_t pid) {
    @autoreleasepool {
        NSRunningApplication *app = [NSRunningApplication runningApplicationWithProcessIdentifier:(pid_t)pid];
        if (!app) {
            return false;
        }
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
        return [app activateWithOptions:(NSApplicationActivateAllWindows | NSApplicationActivateIgnoringOtherApps)] ? true : false;
#pragma clang diagnostic pop
    }
}
