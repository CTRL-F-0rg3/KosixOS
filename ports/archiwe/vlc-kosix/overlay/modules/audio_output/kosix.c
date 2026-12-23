/*****************************************************************************
 * kosix.c: KosixOS audio output, a stream to the soundd server
 *****************************************************************************
 * This program is free software; you can redistribute it and/or modify it
 * under the terms of the GNU Lesser General Public License as published by
 * the Free Software Foundation; either version 2.1 of the License, or
 * (at your option) any later version.
 *****************************************************************************/

#ifdef HAVE_CONFIG_H
# include "config.h"
#endif

#include <fcntl.h>
#include <unistd.h>

#include <vlc_common.h>
#include <vlc_aout.h>
#include <vlc_fs.h>
#include <vlc_plugin.h>

/* soundd takes 48 kHz signed 16-bit stereo and plays it in order. */
#define PCM_PATH "audio:pcm"
#define PCM_RATE 48000

static int Open(vlc_object_t *);
static void Close(vlc_object_t *);

vlc_module_begin()
    set_shortname("KosixOS")
    set_description(N_("KosixOS audio output"))
    set_subcategory(SUBCAT_AUDIO_AOUT)
    set_capability("audio output", 100)
    set_callbacks(Open, Close)
    add_shortcut("kosix")
vlc_module_end()

typedef struct aout_sys_t {
    int fd;
} aout_sys_t;

static void Play(audio_output_t *aout, block_t *block, vlc_tick_t date)
{
    aout_sys_t *sys = aout->sys;
    const uint8_t *data = block->p_buffer;
    size_t left = block->i_buffer;

    while (left > 0) {
        ssize_t n = write(sys->fd, data, left);
        if (n <= 0)
            break;
        data += n;
        left -= n;
    }
    block_Release(block);
    (void)date;
}

static void Flush(audio_output_t *aout)
{
    (void)aout;
}

static int Start(audio_output_t *aout, audio_sample_format_t *restrict fmt)
{
    aout_sys_t *sys = aout->sys;

    if (aout_FormatNbChannels(fmt) == 0 || AOUT_FMT_SPDIF(fmt))
        return VLC_EGENERIC;

    sys->fd = vlc_open(PCM_PATH, O_WRONLY);
    if (sys->fd < 0) {
        msg_Err(aout, "cannot open %s: is soundd running?", PCM_PATH);
        return VLC_EGENERIC;
    }

    fmt->i_format = VLC_CODEC_S16N;
    fmt->i_rate = PCM_RATE;
    fmt->channel_type = AUDIO_CHANNEL_TYPE_BITMAP;
    fmt->i_physical_channels = AOUT_CHANS_STEREO;
    aout_FormatPrepare(fmt);
    return VLC_SUCCESS;
}

static void Stop(audio_output_t *aout)
{
    aout_sys_t *sys = aout->sys;
    vlc_close(sys->fd);
    sys->fd = -1;
}

static int Open(vlc_object_t *obj)
{
    audio_output_t *aout = (audio_output_t *)obj;
    aout_sys_t *sys = calloc(1, sizeof(*sys));
    if (sys == NULL)
        return VLC_ENOMEM;

    sys->fd = -1;
    aout->sys = sys;
    aout->start = Start;
    aout->stop = Stop;
    aout->play = Play;
    aout->pause = NULL;
    aout->flush = Flush;
    aout->volume_set = NULL;
    aout->mute_set = NULL;
    return VLC_SUCCESS;
}

static void Close(vlc_object_t *obj)
{
    audio_output_t *aout = (audio_output_t *)obj;
    free(aout->sys);
}
