/* SPDX-License-Identifier: GPL-3.0-or-later
 * PengVIn queues frames but accepts and returns sample counts. The stream is
 * private to the mod. No system device, master gain or title PCM is changed. */
static void *audio_thread(void *arg) {
    const pengvin_audio_api_t *a = arg;
    int sounds = santa_voice_load();
    if (sounds != SANTA_CLIPS) logf_("sleigh: loaded %d of %d sounds", sounds, SANTA_CLIPS);
    if (fpv_audio_configure(AUDIO_RATE, 2) != FPV_OK) {
        logf_("audio: libfpv refused 48 kHz stereo: %s", fpv_last_error());
        return NULL;
    }
    uint32_t stream = a->stream_open(a->ctx, AUDIO_RATE, 2, 1.f);
    if (!stream) {
        logf_("audio: PengVIn could not open a PCM stream");
        return NULL;
    }
    logf_("audio: PengVIn 48 kHz stereo, %d ms queue", AUDIO_BUFFERS * AUDIO_FRAMES * 1000 / AUDIO_RATE);
    Shaper shaper = {0};
    float samples[AUDIO_FRAMES * 2];
    size_t sent = AUDIO_FRAMES * 2;
    int playing = 0;
    unsigned dropouts = 0;
    uint64_t report = GetTickCount64();
    while (!atomic_load(&g_stopping)) {
        int active = __atomic_load_n(&g_bridge.state, __ATOMIC_ACQUIRE) == STATE_FLYING;
        if (active) {
            size_t queued = a->stream_queued(a->ctx, stream);
            if (playing && !queued) ++dropouts;
            while (queued + AUDIO_FRAMES <= AUDIO_FRAMES * AUDIO_BUFFERS) {
                if (sent == AUDIO_FRAMES * 2) {
                    fpv_audio_read(samples, AUDIO_FRAMES);
                    if (santa_read(&g_sleigh_audio)) {
                        // Drain libfpv on every aircraft, including the silent sleigh.
                        memset(samples, 0, sizeof samples);
                        santa_voice_mix(samples, AUDIO_FRAMES);
                    } else {
                        shape(samples, AUDIO_FRAMES, &shaper, __atomic_load_n(&g_soft_tone, __ATOMIC_RELAXED));
                    }
                    sent = 0;
                }
                size_t n = a->stream_write(a->ctx, stream, samples + sent, AUDIO_FRAMES * 2 - sent);
                if (!n || n % 2 || n > AUDIO_FRAMES * 2 - sent) break;
                queued += n / 2;
                sent += n;
            }
        } else if (playing) {
            a->stream_flush(a->ctx, stream);
            sent = AUDIO_FRAMES * 2;
            shaper = (Shaper){0};
        }
        playing = active;
        uint64_t now = GetTickCount64();
        if (now - report >= 10000) {
            if (dropouts) logf_("audio: %u empty queues in the last 10 s", dropouts);
            if (shaper.peak > 0.01f) logf_("audio: loudest %.3f RMS in the last 10 s", shaper.peak);
            report = now;
            dropouts = 0;
            shaper.peak = 0;
        }
        sleep_until_us(monotonic_us() + 5000);
    }
    a->stream_close(a->ctx, stream);
    return NULL;
}

static void start_audio(void) {
    if (!g_host) return;
    int e = pthread_create(&g_audio_thread, NULL, audio_thread, (void *)&g_host->audio);
    if (e) logf_("audio: cannot start thread (%s)", strerror(e));
    else g_audio_started = 1;
}
