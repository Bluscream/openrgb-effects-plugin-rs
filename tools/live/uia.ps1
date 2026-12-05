<#
.SYNOPSIS
  UI Automation for live tests: acts on form items by id (the SDK sets each item's id as its
  Qt objectName, which UI Automation exposes as AutomationId).
.EXAMPLE
  uia.ps1 -ProcessId 123 -Id dev.select_all -Toggle
  uia.ps1 -ProcessId 123 -Id e3.speed -Value 77
  uia.ps1 -ProcessId 123 -Id e3.info -Toggle
  uia.ps1 -ProcessId 123 -List e3.
#>
param([Parameter(Mandatory)][int]$ProcessId, [string]$Id, [switch]$Toggle, [switch]$Invoke, [double]$Value = [double]::NaN,
      [string]$Text, [string]$List, [string]$Tab, [int]$PageIndex = -1)
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$A = [Windows.Automation.AutomationElement]
$win = $A::RootElement.FindFirst('Children', (New-Object Windows.Automation.PropertyCondition($A::ProcessIdProperty, $ProcessId)))
if (-not $win) { throw 'window not found' }
if ($Tab) {
    $c = New-Object Windows.Automation.AndCondition(
        (New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty, [Windows.Automation.ControlType]::TabItem)),
        (New-Object Windows.Automation.PropertyCondition($A::NameProperty, $Tab)))
    $win.FindFirst('Descendants', $c).GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
    Start-Sleep -Milliseconds 500
}
if ($PageIndex -ge 0) {
    # The effect tabs (west side) have no titles: pick them by position (0 = placeholder).
    $pages = $win.FindAll('Descendants', (New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty, [Windows.Automation.ControlType]::TabItem))) |
        Where-Object { $_.Current.AutomationId -like '*.tabs.qt_tabwidget_tabbar' }
    @($pages)[$PageIndex].GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
    Start-Sleep -Milliseconds 500
    "page $PageIndex of $(@($pages).Count)"
}
if ($List) {
    $win.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.AutomationId -like "*$List*" } |
        ForEach-Object { '{0} | {1} | {2}' -f ($_.Current.AutomationId -replace '^.*tabs\.qt_tabwidget_stackedwidget\.QWidget\.', ''), $_.Current.ControlType.ProgrammaticName, $_.Current.Name }
    return
}
if (-not $Id) { return }
# Qt nests object names in AutomationId paths on some versions; match the last segment too.
$el = $win.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition) |
    Where-Object { $_.Current.AutomationId -eq $Id -or $_.Current.AutomationId -like "*.$Id" -or $_.Current.AutomationId -like "*/$Id" } |
    Select-Object -First 1
if (-not $el) { throw "no element with id $Id" }
if ($Toggle) { $el.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle(); "toggled $Id" }
if ($Invoke) { $el.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); "invoked $Id" }
if (-not [double]::IsNaN($Value)) { $el.GetCurrentPattern([Windows.Automation.RangeValuePattern]::Pattern).SetValue($Value); "set $Id = $Value" }
if ($Text) { $el.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($Text); "typed $Id" }
Start-Sleep -Milliseconds 400
