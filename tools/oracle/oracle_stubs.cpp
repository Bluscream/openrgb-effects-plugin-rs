// SPDX-License-Identifier: GPL-2.0-or-later
//
// Just enough of OpenRGB for RGBController_Virtual to link: logging goes nowhere.
#include "LogManager.h"

LogManager* LogManager::instance = nullptr;

LogManager::LogManager() {}
LogManager::~LogManager() {}

LogManager* LogManager::get()
{
    if(instance == nullptr)
    {
        instance = new LogManager();
    }
    return instance;
}

void LogManager::LogEntry(const char*, int, unsigned int, const char*, ...) {}
