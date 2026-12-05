// SPDX-License-Identifier: GPL-2.0-or-later
//
// Stand-ins for the audio effects: AudioManager hands out the window the oracle generated for
// the current frame, the global settings are the defaults, and now playing has no palette.
#include <cstring>

#include "Audio/AudioManager.h"
#include "AudioSettings.h"
#include "NowPlayingService.h"
#include "OpenRGBEffectSettings.h"

GlobalSettingsStruct OpenRGBEffectSettings::globalSettings;

namespace
{
    float g_window[512] = {};
}

void oracle_set_audio(const float* window)
{
    memcpy(g_window, window, sizeof(g_window));
}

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

std::vector<char*> AudioManager::GetAudioDevices()
{
    return {};
}

void AudioManager::Capture(int, float* buf)
{
    memcpy(buf, g_window, sizeof(g_window));
}

void AudioManager::RegisterClient(int, void*) {}
void AudioManager::UnRegisterClient(int, void*) {}

// The dialog only mirrors the settings into widgets (AudioSettings.cpp pulls in the whole
// plugin); with in-range values its slots write back what it shows, so a no-op is equivalent.
AudioSettings::AudioSettings(QWidget* parent) : QDialog(parent), ui(nullptr), settings(nullptr) {}
AudioSettings::~AudioSettings() {}
void AudioSettings::SetSettings(Audio::AudioSettingsStruct* s) { settings = s; }
void AudioSettings::on_audio_device_currentIndexChanged(int) {}
void AudioSettings::on_amplitude_valueChanged(int) {}
void AudioSettings::on_avg_mode_currentIndexChanged(int) {}
void AudioSettings::on_avg_size_valueChanged(int) {}
void AudioSettings::on_window_mode_currentIndexChanged(int) {}
void AudioSettings::on_decay_valueChanged(int) {}
void AudioSettings::on_filter_constant_valueChanged(double) {}
void AudioSettings::on_nrml_ofst_valueChanged(double) {}
void AudioSettings::on_nrml_scl_valueChanged(double) {}
void AudioSettings::on_restoreDefaultSettings_clicked() {}
void AudioSettings::on_restoreDefaultEQ_clicked() {}

NowPlayingService* NowPlayingService::Get()
{
    static NowPlayingService instance;
    return &instance;
}

NowPlayingService::NowPlayingService() {}
NowPlayingService::~NowPlayingService() {}

NowPlayingInfo NowPlayingService::Snapshot()
{
    return NowPlayingInfo();
}

std::vector<RGBColor> NowPlayingService::PaletteRGB(size_t)
{
    return {};
}
