/*****************************************************************************
 * kosix.c: KosixOS video output, a window of the loom compositor
 *****************************************************************************
 * This program is free software; you can redistribute it and/or modify it
 * under the terms of the GNU Lesser General Public License as published by
 * the Free Software Foundation; either version 2.1 of the License, or
 * (at your option) any later version.
 *****************************************************************************/

#ifdef HAVE_CONFIG_H
# include "config.h"
#endif

#include <vlc_common.h>
#include <vlc_interface.h>
#include <vlc_plugin.h>
#include <vlc_vout_display.h>

#include <kosix/ui.h>

#define SCREEN_SHARE_PERCENT 85

static int Open(vout_display_t *vd, video_format_t *fmtp, vlc_video_context *context);
static void Close(vout_display_t *vd);

vlc_module_begin()
    set_shortname(N_("KosixOS"))
    set_description(N_("KosixOS video output"))
    set_subcategory(SUBCAT_VIDEO_VOUT)
    set_callback_display(Open, 100)
    add_shortcut("kosix")
vlc_module_end()

typedef struct vout_display_sys_t {
    struct kx_window window;
} vout_display_sys_t;

/* Largest size with the video's aspect ratio that fits in max_w × max_h. */
static void fit(unsigned w, unsigned h, unsigned max_w, unsigned max_h, unsigned *out_w, unsigned *out_h)
{
    if (w * max_h > h * max_w) {
        *out_w = max_w;
        *out_h = h * max_w / w;
    } else {
        *out_w = w * max_h / h;
        *out_h = max_h;
    }
}

static void Pump(vout_display_t *vd)
{
    vout_display_sys_t *sys = vd->sys;
    struct kx_event ev;

    while (kx_ui_next_event(&sys->window, &ev, 0)) {
        bool quit = ev.type == KX_EVENT_CLOSE
            || (ev.type == KX_EVENT_KEY && ev.pressed && ev.key == KX_KEY_ESCAPE);
        if (quit)
            libvlc_Quit(vlc_object_instance(vd));
    }
}

static void Display(vout_display_t *vd, picture_t *picture)
{
    vout_display_sys_t *sys = vd->sys;
    struct kx_canvas *c = &sys->window.canvas;
    const video_format_t *fmt = &picture->format;
    const plane_t *plane = &picture->p[0];

    Pump(vd);
    if (sys->window.closed || c->width <= 0 || c->height <= 0)
        return;

    unsigned src_w = fmt->i_visible_width, src_h = fmt->i_visible_height;
    unsigned shown_w = src_w * (fmt->i_sar_num ? fmt->i_sar_num : 1) / (fmt->i_sar_den ? fmt->i_sar_den : 1);
    unsigned dst_w, dst_h;
    fit(shown_w ? shown_w : src_w, src_h, c->width, c->height, &dst_w, &dst_h);
    unsigned left = (c->width - dst_w) / 2, top = (c->height - dst_h) / 2;

    for (int y = 0; y < c->height; y++) {
        uint32_t *row = c->pixels + (size_t)y * c->stride;
        if ((unsigned)y < top || (unsigned)y >= top + dst_h) {
            for (int x = 0; x < c->width; x++)
                row[x] = 0xFF000000;
            continue;
        }
        unsigned sy = fmt->i_y_offset + (y - top) * src_h / dst_h;
        const uint32_t *src = (const uint32_t *)(plane->p_pixels + (size_t)sy * plane->i_pitch) + fmt->i_x_offset;
        for (int x = 0; x < c->width; x++) {
            if ((unsigned)x < left || (unsigned)x >= left + dst_w)
                row[x] = 0xFF000000;
            else
                row[x] = src[(x - left) * src_w / dst_w] | 0xFF000000;
        }
    }
    kx_window_present(&sys->window);
}

/* The picture is scaled to the window in Display, whatever VLC lays out. */
static int SetDisplaySize(vout_display_t *vd, unsigned width, unsigned height)
{
    (void)vd; (void)width; (void)height;
    return VLC_SUCCESS;
}

static const struct vlc_display_operations ops = {
    .close = Close,
    .display = Display,
    .set_display_size = SetDisplaySize,
};

static int Open(vout_display_t *vd, video_format_t *fmtp, vlc_video_context *context)
{
    (void)context;
    if (!kx_ui_connect()) {
        msg_Err(vd, "no connection to the compositor");
        return VLC_EGENERIC;
    }

    vout_display_sys_t *sys = calloc(1, sizeof(*sys));
    if (sys == NULL)
        return VLC_ENOMEM;

    unsigned w = fmtp->i_visible_width, h = fmtp->i_visible_height;
    unsigned max_w = kx_ui_screen_width() * SCREEN_SHARE_PERCENT / 100;
    unsigned max_h = kx_ui_screen_height() * SCREEN_SHARE_PERCENT / 100;
    if (w > max_w || h > max_h)
        fit(w, h, max_w, max_h, &w, &h);

    if (!kx_window_open(&sys->window, w, h, "VLC")) {
        msg_Err(vd, "cannot open a window");
        free(sys);
        return VLC_EGENERIC;
    }

    video_format_t fmt = *fmtp;
    fmt.i_chroma = VLC_CODEC_BGRA;
    fmt.orientation = ORIENT_NORMAL;
    *fmtp = fmt;

    vd->sys = sys;
    vd->ops = &ops;
    return VLC_SUCCESS;
}

static void Close(vout_display_t *vd)
{
    vout_display_sys_t *sys = vd->sys;
    kx_window_close(&sys->window);
    free(sys);
}
