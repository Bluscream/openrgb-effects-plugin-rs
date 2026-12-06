<#
.SYNOPSIS
  Minimal OpenRGB SDK client for live tests of the Effects plugin.
.EXAMPLE
  orgb-sdk.ps1 -Port 6743 -LoadProfile effects-test
  orgb-sdk.ps1 -Port 6743 -SaveProfile saved
  orgb-sdk.ps1 -Port 6743 -Plugin 'OpenRGB Effects Rust Plugin' -PacketId 0          # effect list
  orgb-sdk.ps1 -Port 6743 -Plugin 'OpenRGB Effects Rust Plugin' -PacketId 20 -Text Comet
#>
param(
    [int]$Port = 6742,
    [string]$LoadProfile,
    [string]$SaveProfile,
    [string]$Plugin,
    [int]$PacketId = -1,
    [string]$Text
)
$ErrorActionPreference = 'Stop'

function Send-Packet($stream, [uint32]$dev, [uint32]$id, [byte[]]$data) {
    $head = [byte[]](0x4F, 0x52, 0x47, 0x42) + [BitConverter]::GetBytes($dev) + [BitConverter]::GetBytes($id) +
        [BitConverter]::GetBytes([uint32]$data.Length)
    $stream.Write($head + $data, 0, 16 + $data.Length)
}

function Read-Exact($stream, [int]$n) {
    $buf = New-Object byte[] $n
    $got = 0
    while ($got -lt $n) {
        $r = $stream.Read($buf, $got, $n - $got)
        if ($r -le 0) { throw 'connection closed' }
        $got += $r
    }
    , $buf
}

function Read-Packet($stream, [uint32]$want) {
    while ($true) {
        $head = Read-Exact $stream 16
        $id = [BitConverter]::ToUInt32($head, 8)
        $size = [BitConverter]::ToUInt32($head, 12)
        $data = if ($size -gt 0) { Read-Exact $stream $size } else { [byte[]]@() }
        if ($id -eq $want) { return , $data }
    }
}

function Str([string]$s) { [Text.Encoding]::UTF8.GetBytes($s) + [byte[]](0) }

$client = New-Object Net.Sockets.TcpClient('127.0.0.1', $Port)
$client.ReceiveTimeout = 5000
$s = $client.GetStream()
Send-Packet $s 0 40 ([BitConverter]::GetBytes([uint32]6))
$version = [BitConverter]::ToUInt32((Read-Packet $s 40), 0)
Send-Packet $s 0 50 (Str 'effects-rs-live-test')
"server protocol $version"

if ($LoadProfile) { Send-Packet $s 0 152 (Str $LoadProfile); Start-Sleep -Milliseconds 800; "loaded $LoadProfile" }
if ($SaveProfile) { Send-Packet $s 0 151 (Str $SaveProfile); Start-Sleep -Milliseconds 800; "saved $SaveProfile" }

if ($Plugin -and $PacketId -ge 0) {
    Send-Packet $s 0 200 ([byte[]]@())
    $list = Read-Packet $s 200
    if ($env:ORGB_SDK_DUMP) { ($list[0..[Math]::Min(160, $list.Length - 1)] | ForEach-Object { '{0:X2}' -f $_ }) -join ' ' }
    # data size u32, count u16, then per plugin: name, description, version, index u32, protocol u32
    $pos = 4; $count = [BitConverter]::ToUInt16($list, $pos); $pos += 2
    $index = -1
    for ($i = 0; $i -lt $count; $i++) {
        $strings = @()
        for ($k = 0; $k -lt 3; $k++) {
            $len = [BitConverter]::ToUInt16($list, $pos); $pos += 2
            $strings += [Text.Encoding]::UTF8.GetString($list, $pos, [Math]::Max(0, $len - 1)); $pos += $len
        }
        $pidx = [BitConverter]::ToUInt32($list, $pos); $pos += 8
        if ($strings[0] -eq $Plugin) { $index = $pidx }
    }
    if ($index -lt 0) { throw "plugin '$Plugin' not found" }
    $payload = [BitConverter]::GetBytes([uint32]$PacketId)
    if ($Text) { $t = Str $Text; $payload += [BitConverter]::GetBytes([uint16]$t.Length) + $t }
    Send-Packet $s $index 201 $payload
    if ($PacketId -eq 0) {
        $reply = Read-Packet $s 201
        if ($env:ORGB_SDK_DUMP) { ($reply[0..[Math]::Min(80, $reply.Length - 1)] | ForEach-Object { '{0:X2}' -f $_ }) -join ' ' }
        # The server prefixes the plugin's reply with the plugin packet id.
        $pos = 8; $n = [BitConverter]::ToUInt16($reply, $pos); $pos += 2
        for ($i = 0; $i -lt $n; $i++) {
            $len = [BitConverter]::ToUInt16($reply, $pos); $pos += 2
            $name = [Text.Encoding]::UTF8.GetString($reply, $pos, $len - 1); $pos += $len
            $len = [BitConverter]::ToUInt16($reply, $pos); $pos += 2
            $pos += $len
            $on = $reply[$pos]; $pos += 1
            "effect: $name running=$on"
        }
    } else {
        Start-Sleep -Milliseconds 500
        "sent plugin packet $PacketId"
    }
}
$client.Close()
