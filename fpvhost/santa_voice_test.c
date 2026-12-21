/* Offline harness. Link the same santa.rc resource as fpvhost.dll. */
#include <assert.h>
#include <stdio.h>
#include "santa_voice.h"

enum { BLOCK = 480 };
static float buf[2*BLOCK];

static void checkBells(void) {
    SantaMix mix = {.seed = 0x7bc1fdeu};
    unsigned seen[2] = {0}, minStep=26667, maxStep=0;
    for (int n=0; n<256; ++n) {
        unsigned prev[] = {mix.last[0],mix.last[1]};
        santa_shake(&mix);
        if (n&1) assert(mix.swing + mix.beat == 26667);
        else {
            if (mix.beat<minStep) minStep=mix.beat;
            if (mix.beat>maxStep) maxStep=mix.beat;
        }
        for (int i=0; i<2; ++i) {
            unsigned take = mix.last[i];
            SantaBell *bell = &mix.bells[2*(n&1)+i];
            assert(take<BELL_SET && take!=prev[i]);
            assert(bell->pcm==santa_clips[SANTA_CALLS].pcm+(i*BELL_SET+take)*BELL_LENGTH);
            assert(bell->step>0 && (BELL_LENGTH-bell->offset)/bell->step<26667);
            seen[i] |= 1u<<take;
        }
    }
    assert(seen[0]==255 && seen[1]==255 && maxStep-minStep>2000);
}

static float block(FILE *wav) {
    float power = 0;
    memset(buf, 0, sizeof buf);
    santa_voice_mix(buf, BLOCK);
    for (int i=0; i<2*BLOCK; ++i) {
        float x = buf[i];
        assert(isfinite(x) && fabsf(x) < .60f);
        power += x*x;
        if (wav) {
            int16_t pcm = (int16_t)(x*32767);
            assert(fwrite(&pcm,2,1,wav)==1);
        }
    }
    return sqrtf(power / (2*BLOCK));
}

static FILE *preview(const char *path) {
    FILE *wav = fopen(path, "wb");
    assert(wav);
    unsigned header[] = {0x46464952u,0,0x45564157u,0x20746d66u,16,0x00020001u,
                         48000,192000,0x00100004u,0x61746164u,0};
    assert(fwrite(header,sizeof header,1,wav)==1);
    return wav;
}

int main(int argc, char **argv) {
    assert(santa_voice_load() == SANTA_CLIPS);
    checkBells();
    santa_bell_seed = 0x129df75b; // Repeatable offline preview.
    FILE *wav = argc > 1 ? preview(argv[1]) : NULL;
    santa_voice_update(1,0,.01f);
    assert(!block(NULL));
    int since = 0;
    for (int call=0; call<6; ++call) {
        int want = call % SANTA_CALLS;
        do {
            ++since;
            santa_voice_update(1,1,.01f);
            if (santa_request >= SANTA_FIRST) break;
            assert(santa_request == SANTA_BELLS && since <= 6001);
            float rms = block(call == 0 ? wav : NULL);
            assert(rms > .0004f && rms < .042f);
        } while (1);
        assert(call ? since>=3500 && since<=6001 : since>=800 && since<=1200);
        assert(santa_request == SANTA_FIRST + want);
        float peak = 0;
        for (unsigned tick=0;tick<santa_clips[want].frames/240+55;++tick) {
            float rms = block(call < SANTA_CALLS ? wav : NULL);
            peak = fmaxf(peak,rms);
            assert(rms > .00035f);
            santa_voice_update(1,1,.01f);
        }
        assert(peak > .075f);
        printf("clip %d at %.2fs, peak RMS %.3f\n",want,since*.01f,peak);
        since = santa_clips[want].frames/240+55;
        while (santa_request>=SANTA_FIRST) {
            assert(++since <= 602);
            block(NULL);
            santa_voice_update(1,1,.01f);
        }
    }
    if (wav) {
        unsigned len = (unsigned)ftell(wav) - 44, size = len+36;
        fseek(wav,4,SEEK_SET); fwrite(&size,4,1,wav);
        fseek(wav,40,SEEK_SET); fwrite(&len,4,1,wav);
        fclose(wav);
    }
    for (int i=0;i<620;i++) santa_voice_update(1,1,.01f);
    assert(santa_request==SANTA_BELLS && block(NULL)<.042f);
    // The audio-off flag silences the harness on its own, too. Re-enabling
    // starts with bells and never queues up speech from the muted interval.
    for (int i=0; i<6500; ++i) {
        santa_voice_update(0,1,.01f);
        assert(!block(NULL));
    }
    santa_voice_update(1,1,.01f);
    assert(santa_request==SANTA_BELLS && block(NULL)>.001f);
    for (int mute=0;mute<2;mute++) {
        for(int i=0; santa_request<SANTA_FIRST; i++) {
            assert(i<6200);
            santa_voice_update(1,1,.01f);
        }
        for (int i=0; i<50; ++i) block(NULL);
        santa_voice_update(mute,!mute,.01f);
        assert(santa_request==0 && !block(NULL));
        santa_voice_update(1,1,.01f);
        assert(santa_request==SANTA_BELLS && block(NULL)>.001f);
    }
    float first[2*BLOCK];
    for (int flight=0; flight<16; ++flight) {
        santa_voice_update(0,0,.01f);
        assert(!block(NULL));
        for (int i=0; i<260; ++i) {
            santa_voice_update(1,1,.01f);
            float rms=block(NULL);
            assert(rms>.0004f && rms<.042f);
            if (!i) {
                if (flight) assert(memcmp(buf,first,sizeof buf));
                memcpy(first,buf,sizeof first);
            }
        }
    }
    puts("Bell variation, restart, speech rotation, cadence, level, expiry and cancellation passed.");
}
