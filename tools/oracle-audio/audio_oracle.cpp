/*---------------------------------------------------------------------------------------------*\
| Audio oracle: runs the C++ plugin's AudioSignalProcessor (and chuck_fft) on generated capture  |
| windows and prints the spectra as float bit patterns, so the Rust port can be compared         |
| exactly (crates/effects-core/tests/audio_oracle.rs).                                          |
|                                                                                               |
|   audio_oracle.exe audio_cases.json > audio_out.json                                          |
\*---------------------------------------------------------------------------------------------*/

#include "Audio/AudioManager.h"
#include "Audio/AudioSignalProcessor.h"
#include "nlohmann/json.hpp"

#include <cstdint>
#include <cstring>
#include <fstream>
#include <iostream>

using json = nlohmann::json;

/*---------------------------------------------------------*\
| Stub AudioManager: Capture copies the current test window |
\*---------------------------------------------------------*/
static float g_window[512];
static bool  g_captured = true;

AudioManager* AudioManager::instance;

AudioManager* AudioManager::get()
{
    if(!instance)
    {
        instance = new AudioManager();
    }
    return instance;
}

AudioManager::AudioManager() {}
AudioManager::~AudioManager() {}

void AudioManager::Capture(int, float* buf)
{
    if(g_captured)
    {
        memcpy(buf, g_window, sizeof(g_window));
    }
}

/*---------------------------------------------------------*\
| Inputs, generated identically by the Rust test            |
\*---------------------------------------------------------*/
static uint32_t lcg_next(uint32_t& state)
{
    state = state * 1664525u + 1013904223u;
    return state;
}

static void make_window(const json& c, int frame, uint32_t& state)
{
    std::string kind = c.value("input", "noise");
    float scale = c.value("scale", 0.1f);
    int period = c.value("period", 8);
    for(int k = 0; k < 256; k++)
    {
        float v = 0.0f;
        if(kind == "noise")
        {
            v = (float)((lcg_next(state) >> 8) & 0xFFFF) / 65536.0f - 0.5f;
        }
        else if(kind == "square")
        {
            v = (((k + frame) / period) % 2) ? 1.0f : -1.0f;
        }
        else if(kind == "impulse")
        {
            v = (k == (frame * 7) % 256) ? 1.0f : 0.0f;
        }
        v *= scale;
        g_window[2 * k]     = v;
        g_window[2 * k + 1] = v;
    }
}

static json bits(const float* values, int count)
{
    json out = json::array();
    for(int i = 0; i < count; i++)
    {
        uint32_t b;
        memcpy(&b, &values[i], 4);
        out.push_back(b);
    }
    return out;
}

int main(int argc, char** argv)
{
    if(argc < 2)
    {
        std::cerr << "usage: audio_oracle audio_cases.json" << std::endl;
        return 1;
    }
    std::ifstream file(argv[1]);
    json cases = json::parse(file);
    json results = json::array();

    for(const json& c : cases)
    {
        Audio::AudioSettingsStruct s;
        const json& js = c.value("settings", json::object());
        s.amplitude       = js.value("amplitude", s.amplitude);
        s.avg_mode        = js.value("avg_mode", s.avg_mode);
        s.avg_size        = js.value("avg_size", s.avg_size);
        s.window_mode     = js.value("window_mode", s.window_mode);
        s.decay           = js.value("decay", s.decay);
        s.filter_constant = js.value("filter_constant", s.filter_constant);
        s.nrml_ofst       = js.value("nrml_ofst", s.nrml_ofst);
        s.nrml_scl        = js.value("nrml_scl", s.nrml_scl);
        if(js.contains("equalizer"))
        {
            for(int i = 0; i < 16; i++)
            {
                s.equalizer[i] = js["equalizer"][i].get<float>();
            }
        }

        int fps    = c.value("fps", 60);
        int frames = c.value("frames", 4);
        g_captured = c.value("captured", true);
        uint32_t state = c.value("seed", 1u);

        AudioSignalProcessor p;
        p.SetNormalization(&s);
        json out_frames = json::array();
        for(int f = 0; f < frames; f++)
        {
            make_window(c, f, state);
            p.Process(fps, &s);
            json fr;
            fr["fft"]  = bits(p.Data().fft, 256);
            fr["fltr"] = bits(p.Data().fft_fltr, 256);
            out_frames.push_back(fr);
        }
        json r;
        r["name"]   = c["name"];
        r["frames"] = out_frames;
        results.push_back(r);
    }
    std::cout << results.dump() << std::endl;
    return 0;
}
