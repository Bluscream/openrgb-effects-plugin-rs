// SPDX-License-Identifier: GPL-2.0-or-later
//
// Runs C++ effects on the cases in a JSON file and prints the LED colours of the requested
// frames as JSON: {"results": [{"name": ..., "frames": {"<n>": [[zone colours], ...]}}]}.
// Colours are OpenRGB RGBColor numbers (0x00BBGGRR).
#include <QApplication>

#include <fstream>
#include <iostream>
#include <memory>

#include "ControllerZone.h"
#include "EffectListManager.h"
#include "RGBController_Virtual.h"

#ifdef _WIN32
#include <windows.h>
#endif

using json = nlohmann::json;

void oracle_set_audio(const float* window);

namespace
{

// The capture window of frame `frame` for a case's "audio" spec, generated exactly like
// crates/effects-core/tests/oracle.rs does: noise from an LCG, a square wave or an impulse,
// each value doubled into a pair as the WASAPI capture thread stores it.
void makeAudio(const json& spec, int frame, uint32_t& state)
{
    const std::string kind   = spec.value("input", std::string("noise"));
    const float       scale  = spec.value("scale", 0.1f);
    const int         period = spec.value("period", 8);
    float             window[512];
    for(int k = 0; k < 256; k++)
    {
        float v = 0.0f;
        if(kind == "noise")
        {
            state = state * 1664525u + 1013904223u;
            v     = (float)((state >> 8) & 0xFFFF) / 65536.0f - 0.5f;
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
        window[2 * k]     = v;
        window[2 * k + 1] = v;
    }
    oracle_set_audio(window);
}

#ifdef _WIN32
// Prints where a crash happened (module and offset; look the offset up in oracle.map).
LONG WINAPI reportCrash(EXCEPTION_POINTERS* info)
{
    if(info->ExceptionRecord->ExceptionCode != EXCEPTION_ACCESS_VIOLATION)
    {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    void*   address = info->ExceptionRecord->ExceptionAddress;
    HMODULE module  = nullptr;
    char    name[MAX_PATH] = "?";
    GetModuleHandleExA(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                       static_cast<LPCSTR>(address), &module);
    GetModuleFileNameA(module, name, MAX_PATH);
    std::cerr << "access violation in " << name << " at +0x" << std::hex
              << (reinterpret_cast<char*>(address) - reinterpret_cast<char*>(module)) << std::dec << "\n";
    return EXCEPTION_CONTINUE_SEARCH;
}
#endif

zone makeZone(const json& spec, std::vector<unsigned int>& map_storage)
{
    zone z;
    const std::string type = spec.value("type", std::string("linear"));
    z.name                 = type;
    if(type == "matrix")
    {
        const unsigned int w = spec.value("width", 1U);
        const unsigned int h = spec.value("height", 1U);
        z.type               = ZONE_TYPE_MATRIX;
        z.leds_count         = spec.contains("leds") ? spec["leds"].get<unsigned int>() : w * h;
        map_storage          = spec.contains("map") ? spec["map"].get<std::vector<unsigned int>>() : std::vector<unsigned int>();
        if(map_storage.empty())
        {
            for(unsigned int i = 0; i < w * h; i++)
            {
                map_storage.push_back(i);
            }
        }
        z.matrix_map.Set(h, w, map_storage.data());
    }
    else
    {
        z.type       = type == "single" ? ZONE_TYPE_SINGLE : ZONE_TYPE_LINEAR;
        z.leds_count = spec.value("leds", 1U);
    }
    z.leds_min = z.leds_count;
    z.leds_max = z.leds_count;
    return z;
}

void applyBase(RGBEffect* effect, const json& c)
{
    if(c.contains("fps")) effect->SetFPS(c["fps"]);
    if(c.contains("colors")) effect->SetUserColors(c["colors"].get<std::vector<RGBColor>>());
    if(c.contains("speed")) effect->SetSpeed(c["speed"]);
    if(c.contains("slider2")) effect->SetSlider2Val(c["slider2"]);
    effect->SetRandomColorsEnabled(c.value("random", false));
    effect->SetOnlyFirstColorEnabled(c.value("only_first", false));
    effect->SetBrightness(c.value("brightness", 100));
    effect->SetTemperature(c.value("temperature", 0));
    effect->SetTint(c.value("tint", 0));
    if(c.contains("custom")) effect->LoadCustomSettings(c["custom"]);
}

json runCase(json c, const json& default_zones)
{
    if(!c.contains("zones"))
    {
        c["zones"] = default_zones;
    }
    RGBEffect* effect = EffectListManager::get()->GetEffectConstructor(c["class"])();
    applyBase(effect, c);

    std::vector<std::vector<unsigned int>> maps(c["zones"].size());
    RGBController_Setup                    setup{};
    setup.name = "Oracle";
    mode direct;
    direct.name       = "Direct";
    direct.flags      = MODE_FLAG_HAS_PER_LED_COLOR;
    direct.color_mode = MODE_COLORS_PER_LED;
    setup.modes       = {direct};
    for(std::size_t i = 0; i < c["zones"].size(); i++)
    {
        setup.zones.push_back(makeZone(c["zones"][i], maps[i]));
    }
    auto controller = std::make_unique<RGBController_Virtual>(&setup);

    std::vector<std::unique_ptr<ControllerZone>> owned;
    std::vector<ControllerZone*>                 zones;
    for(std::size_t i = 0; i < c["zones"].size(); i++)
    {
        const bool reverse = c["zones"][i].value("reverse", false);
        owned.push_back(std::make_unique<ControllerZone>(controller.get(), static_cast<unsigned int>(i), reverse, 100, true, false));
        zones.push_back(owned.back().get());
    }
    effect->OnControllerZonesListChanged(zones);

    const std::vector<int> capture = c["capture"].get<std::vector<int>>();
    const int              frames  = c["frames"];
    json                   out     = {{"name", c["name"]}, {"frames", json::object()}};
    const bool audio = c.contains("audio");
    uint32_t   audio_state = audio ? c["audio"].value("seed", 1u) : 1u;
    for(int f = 1; f <= frames; f++)
    {
        if(audio)
        {
            makeAudio(c["audio"], f, audio_state);
        }
        effect->StepEffect(zones);
        if(std::find(capture.begin(), capture.end(), f) == capture.end())
        {
            continue;
        }
        json frame = json::array();
        for(std::size_t z = 0; z < zones.size(); z++)
        {
            json colors = json::array();
            for(unsigned int l = 0; l < controller->GetZoneLEDsCount(static_cast<unsigned int>(z)); l++)
            {
                colors.push_back(controller->GetZoneColor(static_cast<unsigned int>(z), l));
            }
            frame.push_back(colors);
        }
        out["frames"][std::to_string(f)] = frame;
    }
    delete effect;
    return out;
}

}

int main(int argc, char** argv)
{
#ifdef _WIN32
    AddVectoredExceptionHandler(1, reportCrash);
#endif
    qputenv("QT_QPA_PLATFORM", "offscreen");
    QApplication app(argc, argv);
    if(argc < 2)
    {
        std::cerr << "usage: oracle <cases.json>\n";
        return 2;
    }
    std::ifstream file(argv[1]);
    const json    cases = json::parse(file);
    json          results = json::array();
    for(const json& c : cases["cases"])
    {
        results.push_back(runCase(c, cases["zones_default"]));
    }
    std::cout << json{{"results", results}}.dump() << "\n";
    return 0;
}
