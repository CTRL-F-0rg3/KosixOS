/*
  KosixOS video driver for SDL3: windows through libkosix (the wire
  protocol of the loom compositor), OpenGL through Mesa EGL pbuffers copied
  into the window on every swap.
*/
#include "SDL_internal.h"

#ifdef SDL_VIDEO_DRIVER_KOSIX

#include <kosix/ui.h>

#include "../SDL_sysvideo.h"
#include "../SDL_egl_c.h"
#include "../../events/SDL_events_c.h"
#include "../../events/SDL_keyboard_c.h"
#include "../../events/SDL_mouse_c.h"
#include "../../events/SDL_windowevents_c.h"

#define KOSIX_DRIVER_NAME "kosix"
#define KOSIX_SURFACE "SDL.internal.window.surface"
#ifndef EGL_PLATFORM_SURFACELESS_MESA
#define EGL_PLATFORM_SURFACELESS_MESA 0x31DD
#endif

#define GL_RGBA_ 0x1908
#define GL_BGRA_ 0x80E1
#define GL_UNSIGNED_BYTE_ 0x1401
#define GL_PACK_ALIGNMENT_ 0x0D05
#define GL_PACK_ROW_LENGTH_ 0x0D02
#define GL_READ_FRAMEBUFFER_ 0x8CA8
#define GL_READ_FRAMEBUFFER_BINDING_ 0x8CAA
#define GL_PIXEL_PACK_BUFFER_ 0x88EB
#define GL_PIXEL_PACK_BUFFER_BINDING_ 0x88ED

typedef void (*glReadPixels_fn)(int, int, int, int, unsigned, unsigned, void *);
typedef void (*glGetIntegerv_fn)(unsigned, int *);
typedef void (*glPixelStorei_fn)(unsigned, int);
typedef void (*glBindFramebuffer_fn)(unsigned, unsigned);
typedef void (*glBindBuffer_fn)(unsigned, unsigned);

struct SDL_WindowData {
    struct kx_window kx;
    EGLSurface egl_surface;
    Uint32 *flipped;
    bool open;
    SDL_Surface *icon; /* ARGB8888 copy, sent whenever the window opens */
};

/* Hidden windows (games create some just for GL contexts) get only a
   pbuffer; the compositor window opens when SDL shows the window. Events
   go to the one shown window. */
static struct {
    SDL_Window *window;
    glReadPixels_fn ReadPixels;
    glGetIntegerv_fn GetIntegerv;
    glPixelStorei_fn PixelStorei;
    glBindFramebuffer_fn BindFramebuffer;
    glBindBuffer_fn BindBuffer;
} kosix;

static Uint8 sdl_button(int button)
{
    switch (button) {
    case 0:
        return SDL_BUTTON_LEFT;
    case 1:
        return SDL_BUTTON_RIGHT;
    case 2:
        return SDL_BUTTON_MIDDLE;
    default:
        return (Uint8)(button + 1);
    }
}

static void KOSIX_PumpEvents(SDL_VideoDevice *_this)
{
    SDL_Window *window = kosix.window;
    if (!window) {
        return;
    }
    SDL_WindowData *data = window->internal;
    struct kx_event ev;
    while (kx_ui_next_event(&data->kx, &ev, 0)) {
        switch (ev.type) {
        case KX_EVENT_RESIZE:
            SDL_SendWindowEvent(window, SDL_EVENT_WINDOW_RESIZED, ev.width, ev.height);
            break;
        case KX_EVENT_KEY:
            SDL_SendKeyboardKey(0, SDL_DEFAULT_KEYBOARD_ID, ev.key, (SDL_Scancode)ev.key, ev.pressed);
            if (ev.pressed && ev.text >= 0x20 && ev.text != 0x7f) {
                char utf8[5] = { 0 };
                SDL_UCS4ToUTF8(ev.text, utf8);
                SDL_SendKeyboardText(utf8);
            }
            break;
        case KX_EVENT_POINTER_MOVE:
            SDL_SetMouseFocus(window);
            SDL_SendMouseMotion(0, window, SDL_DEFAULT_MOUSE_ID, false, (float)ev.x, (float)ev.y);
            break;
        case KX_EVENT_POINTER_RELATIVE:
            SDL_SendMouseMotion(0, window, SDL_DEFAULT_MOUSE_ID, true, (float)ev.x, (float)ev.y);
            break;
        case KX_EVENT_POINTER_DOWN:
        case KX_EVENT_POINTER_UP:
            SDL_SendMouseButton(0, window, SDL_DEFAULT_MOUSE_ID, sdl_button(ev.button), ev.type == KX_EVENT_POINTER_DOWN);
            break;
        case KX_EVENT_SCROLL:
            SDL_SendMouseWheel(0, window, SDL_DEFAULT_MOUSE_ID, (float)ev.scroll_x, (float)-ev.scroll, SDL_MOUSEWHEEL_NORMAL);
            break;
        case KX_EVENT_CLOSE:
            SDL_SendWindowEvent(window, SDL_EVENT_WINDOW_CLOSE_REQUESTED, 0, 0);
            break;
        default:
            break;
        }
    }
}

static bool KOSIX_SetRelativeMouseMode(bool enabled)
{
    if (!kosix.window) {
        return SDL_SetError("No window");
    }
    kx_window_grab(&kosix.window->internal->kx, enabled ? KX_GRAB_RELATIVE : KX_GRAB_NONE);
    return true;
}

static bool open_window(SDL_Window *window)
{
    SDL_WindowData *data = window->internal;
    if (data->open) {
        return true;
    }
    int w = SDL_clamp(window->w, 64, kx_ui_screen_width());
    int h = SDL_clamp(window->h, 64, kx_ui_screen_height());
    if (!kx_window_open(&data->kx, w, h, window->title ? window->title : "")) {
        return SDL_SetError("Cannot open a window (is loom running?)");
    }
    data->open = true;
    kosix.window = window;
    if (data->icon) {
        kx_window_set_icon_pixels(&data->kx, data->icon->pixels, data->icon->w, data->icon->h);
    }
    SDL_SetMouseFocus(window);
    SDL_SetKeyboardFocus(window);
    if (w != window->w || h != window->h) {
        SDL_SendWindowEvent(window, SDL_EVENT_WINDOW_RESIZED, w, h);
    }
    return true;
}

static void close_window(SDL_Window *window)
{
    SDL_WindowData *data = window->internal;
    if (data->open) {
        kx_window_close(&data->kx);
        data->open = false;
    }
    if (kosix.window == window) {
        kosix.window = NULL;
    }
}

static void KOSIX_ShowWindow(SDL_VideoDevice *_this, SDL_Window *window)
{
    open_window(window);
}

static void KOSIX_HideWindow(SDL_VideoDevice *_this, SDL_Window *window)
{
    close_window(window);
}

static bool KOSIX_CreateWindow(SDL_VideoDevice *_this, SDL_Window *window, SDL_PropertiesID create_props)
{
    SDL_WindowData *data = SDL_calloc(1, sizeof(SDL_WindowData));
    if (!data) {
        return false;
    }
    window->internal = data;
    window->x = 0;
    window->y = 0;
    if (window->flags & SDL_WINDOW_OPENGL) {
        if (!_this->egl_data) {
            return SDL_SetError("OpenGL is not loaded");
        }
        /* One pbuffer as big as the screen: resizing the window only changes
           how much of it is read back. */
        data->egl_surface = SDL_EGL_CreateOffscreenSurface(_this, kx_ui_screen_width(), kx_ui_screen_height());
        if (data->egl_surface == EGL_NO_SURFACE) {
            return SDL_SetError("Cannot create an EGL pbuffer");
        }
    } else {
        data->egl_surface = EGL_NO_SURFACE;
    }
    if (!(window->flags & SDL_WINDOW_HIDDEN)) {
        return open_window(window);
    }
    return true;
}

static void KOSIX_DestroyWindow(SDL_VideoDevice *_this, SDL_Window *window)
{
    SDL_WindowData *data = window->internal;
    if (data) {
        close_window(window);
        SDL_EGL_DestroySurface(_this, data->egl_surface);
        SDL_free(data->flipped);
        SDL_DestroySurface(data->icon);
        SDL_free(data);
    }
    window->internal = NULL;
}

static void KOSIX_SetWindowTitle(SDL_VideoDevice *_this, SDL_Window *window)
{
    if (!window->internal->open) {
        return;
    }
    kx_window_set_title(&window->internal->kx, window->title ? window->title : "");
}

static bool KOSIX_SetWindowIcon(SDL_VideoDevice *_this, SDL_Window *window, SDL_Surface *icon)
{
    SDL_WindowData *data = window->internal;
    SDL_Surface *argb = SDL_ConvertSurface(icon, SDL_PIXELFORMAT_ARGB8888);
    if (!argb) {
        return false;
    }
    if (argb->pitch != argb->w * 4) {
        SDL_DestroySurface(argb);
        return SDL_Unsupported();
    }
    SDL_DestroySurface(data->icon);
    data->icon = argb;
    if (data->open) {
        kx_window_set_icon_pixels(&data->kx, argb->pixels, argb->w, argb->h);
    }
    return true;
}

static void KOSIX_SetWindowSize(SDL_VideoDevice *_this, SDL_Window *window)
{
    /* the compositor decides the size; report what the window really is */
    if (!window->internal->open) {
        SDL_SendWindowEvent(window, SDL_EVENT_WINDOW_RESIZED, window->pending.w, window->pending.h);
        return;
    }
    struct kx_canvas *c = &window->internal->kx.canvas;
    SDL_SendWindowEvent(window, SDL_EVENT_WINDOW_RESIZED, c->width, c->height);
}

static bool KOSIX_CreateWindowFramebuffer(SDL_VideoDevice *_this, SDL_Window *window, SDL_PixelFormat *format, void **pixels, int *pitch)
{
    if (!open_window(window)) {
        return false;
    }
    struct kx_canvas *c = &window->internal->kx.canvas;
    *format = SDL_PIXELFORMAT_XRGB8888;
    *pixels = c->pixels;
    *pitch = c->stride * 4;
    return true;
}

static bool KOSIX_UpdateWindowFramebuffer(SDL_VideoDevice *_this, SDL_Window *window, const SDL_Rect *rects, int numrects)
{
    struct kx_window *kx = &window->internal->kx;
    if (!window->internal->open) {
        return true;
    }
    for (int i = 0; i < numrects; i++) {
        kx_window_present_rect(kx, rects[i].x, rects[i].y, rects[i].w, rects[i].h);
    }
    return true;
}

static void KOSIX_DestroyWindowFramebuffer(SDL_VideoDevice *_this, SDL_Window *window)
{
}

static bool KOSIX_GL_LoadLibrary(SDL_VideoDevice *_this, const char *path)
{
    if (!SDL_EGL_LoadLibrary(_this, path, EGL_DEFAULT_DISPLAY, EGL_PLATFORM_SURFACELESS_MESA)) {
        return false;
    }
    _this->egl_data->is_offscreen = true;
    return SDL_EGL_ChooseConfig(_this);
}

static SDL_GLContext KOSIX_GL_CreateContext(SDL_VideoDevice *_this, SDL_Window *window)
{
    SDL_GLContext context = SDL_EGL_CreateContext(_this, window->internal->egl_surface);
    if (context) {
        kosix.ReadPixels = (glReadPixels_fn)SDL_EGL_GetProcAddressInternal(_this, "glReadPixels");
        kosix.GetIntegerv = (glGetIntegerv_fn)SDL_EGL_GetProcAddressInternal(_this, "glGetIntegerv");
        kosix.PixelStorei = (glPixelStorei_fn)SDL_EGL_GetProcAddressInternal(_this, "glPixelStorei");
        kosix.BindFramebuffer = (glBindFramebuffer_fn)SDL_EGL_GetProcAddressInternal(_this, "glBindFramebuffer");
        kosix.BindBuffer = (glBindBuffer_fn)SDL_EGL_GetProcAddressInternal(_this, "glBindBuffer");
    }
    return context;
}

static bool KOSIX_GL_MakeCurrent(SDL_VideoDevice *_this, SDL_Window *window, SDL_GLContext context)
{
    return SDL_EGL_MakeCurrent(_this, window ? window->internal->egl_surface : NULL, context);
}

/* GL rows go bottom-up; the window wants them top-down. */
static void copy_frame(SDL_WindowData *data)
{
    struct kx_canvas *c = &data->kx.canvas;
    int w = c->width, h = c->height;
    if (!data->flipped) {
        data->flipped = SDL_malloc((size_t)kx_ui_screen_width() * kx_ui_screen_height() * 4);
        if (!data->flipped) {
            return;
        }
    }
    int read_fb = 0, pack_buffer = 0, align = 4, row = 0;
    kosix.GetIntegerv(GL_READ_FRAMEBUFFER_BINDING_, &read_fb);
    kosix.GetIntegerv(GL_PIXEL_PACK_BUFFER_BINDING_, &pack_buffer);
    kosix.GetIntegerv(GL_PACK_ALIGNMENT_, &align);
    kosix.GetIntegerv(GL_PACK_ROW_LENGTH_, &row);
    kosix.BindFramebuffer(GL_READ_FRAMEBUFFER_, 0);
    kosix.BindBuffer(GL_PIXEL_PACK_BUFFER_, 0);
    kosix.PixelStorei(GL_PACK_ALIGNMENT_, 4);
    kosix.PixelStorei(GL_PACK_ROW_LENGTH_, 0);
    kosix.ReadPixels(0, 0, w, h, GL_BGRA_, GL_UNSIGNED_BYTE_, data->flipped);
    kosix.BindFramebuffer(GL_READ_FRAMEBUFFER_, (unsigned)read_fb);
    kosix.BindBuffer(GL_PIXEL_PACK_BUFFER_, (unsigned)pack_buffer);
    kosix.PixelStorei(GL_PACK_ALIGNMENT_, align);
    kosix.PixelStorei(GL_PACK_ROW_LENGTH_, row);
    for (int y = 0; y < h; y++) {
        Uint32 *dst = c->pixels + (size_t)y * c->stride;
        const Uint32 *src = data->flipped + (size_t)(h - 1 - y) * w;
        for (int x = 0; x < w; x++) {
            dst[x] = src[x] | 0xff000000u;
        }
    }
}

static bool KOSIX_GL_SwapWindow(SDL_VideoDevice *_this, SDL_Window *window)
{
    SDL_WindowData *data = window->internal;
    if (data->open && kosix.ReadPixels && kosix.GetIntegerv && kosix.PixelStorei && kosix.BindFramebuffer && kosix.BindBuffer) {
        copy_frame(data);
        kx_window_present(&data->kx);
    }
    return SDL_EGL_SwapBuffers(_this, data->egl_surface);
}

static bool KOSIX_VideoInit(SDL_VideoDevice *_this)
{
    if (!kx_ui_connect()) {
        return SDL_SetError("Cannot reach the loom compositor");
    }
    SDL_DisplayMode mode;
    SDL_zero(mode);
    mode.format = SDL_PIXELFORMAT_XRGB8888;
    mode.w = kx_ui_screen_width();
    mode.h = kx_ui_screen_height();
    mode.refresh_rate = 60.0f;
    if (SDL_AddBasicVideoDisplay(&mode) == 0) {
        return false;
    }
    SDL_AddKeyboard(SDL_DEFAULT_KEYBOARD_ID, "keyboard");
    SDL_AddMouse(SDL_DEFAULT_MOUSE_ID, "pointer");
    SDL_GetMouse()->SetRelativeMouseMode = KOSIX_SetRelativeMouseMode;
    return true;
}

static void KOSIX_VideoQuit(SDL_VideoDevice *_this)
{
}

static void KOSIX_DeleteDevice(SDL_VideoDevice *device)
{
    SDL_free(device);
}

static SDL_VideoDevice *KOSIX_CreateDevice(void)
{
    SDL_VideoDevice *device = SDL_calloc(1, sizeof(SDL_VideoDevice));
    if (!device) {
        return NULL;
    }
    device->VideoInit = KOSIX_VideoInit;
    device->VideoQuit = KOSIX_VideoQuit;
    device->PumpEvents = KOSIX_PumpEvents;
    device->CreateSDLWindow = KOSIX_CreateWindow;
    device->DestroyWindow = KOSIX_DestroyWindow;
    device->SetWindowTitle = KOSIX_SetWindowTitle;
    device->SetWindowIcon = KOSIX_SetWindowIcon;
    device->ShowWindow = KOSIX_ShowWindow;
    device->HideWindow = KOSIX_HideWindow;
    device->SetWindowSize = KOSIX_SetWindowSize;
    device->CreateWindowFramebuffer = KOSIX_CreateWindowFramebuffer;
    device->UpdateWindowFramebuffer = KOSIX_UpdateWindowFramebuffer;
    device->DestroyWindowFramebuffer = KOSIX_DestroyWindowFramebuffer;
    device->GL_LoadLibrary = KOSIX_GL_LoadLibrary;
    device->GL_GetProcAddress = SDL_EGL_GetProcAddressInternal;
    device->GL_UnloadLibrary = SDL_EGL_UnloadLibrary;
    device->GL_CreateContext = KOSIX_GL_CreateContext;
    device->GL_MakeCurrent = KOSIX_GL_MakeCurrent;
    device->GL_SetSwapInterval = SDL_EGL_SetSwapInterval;
    device->GL_GetSwapInterval = SDL_EGL_GetSwapInterval;
    device->GL_SwapWindow = KOSIX_GL_SwapWindow;
    device->GL_DestroyContext = SDL_EGL_DestroyContext;
    device->free = KOSIX_DeleteDevice;
    return device;
}

VideoBootStrap KOSIX_bootstrap = {
    KOSIX_DRIVER_NAME, "KosixOS loom video driver",
    KOSIX_CreateDevice,
    NULL,
    false
};

#endif /* SDL_VIDEO_DRIVER_KOSIX */
