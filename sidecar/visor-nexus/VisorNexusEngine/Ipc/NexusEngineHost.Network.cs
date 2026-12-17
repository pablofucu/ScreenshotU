// Network Servers & Integrations (MDM-13: DSU/Cemuhook UDP, DSX UDP mods,
// Sunshine/Moonlight bridge, OSC, OpenRGB, Xbox Game Bar and vJoy Feeder).
// SPDX-License-Identifier: GPL-3.0-or-later

using System;
using System.Collections.Generic;
using System.Linq;
using System.Net;
using DS4Windows;
using DS4Windows.DS4Control;
using DS4Windows.VJoyFeeder;
using DS4WinWPF.DS4Control;

namespace VisorNexusEngine.Ipc
{
    public sealed class NetworkConfigDto
    {
        public int Slot { get; set; }
        // G11.1 DSU / Cemuhook UDP (26760)
        public bool DsuEnabled { get; set; }
        public int DsuPort { get; set; } = 26760;
        public string DsuListenAddress { get; set; } = "127.0.0.1";
        public bool DsuSmoothingEnabled { get; set; }
        public double DsuSmoothingMinCutoff { get; set; } = 0.4;
        public double DsuSmoothingBeta { get; set; } = 0.2;
        // G11.2 DSX UDP (6969)
        public bool DsxEnabled { get; set; }
        public int DsxPort { get; set; } = DSXUdpServer.DEFAULT_PORT;
        public string DsxListenAddress { get; set; } = DSXUdpServer.DEFAULT_LISTEN_ADDRESS;
        // G11.3 Sunshine / Moonlight
        public bool SunshineBridgeEnabled { get; set; }
        public bool UseMoonlight { get; set; }
        public bool UseAdvancedMoonlight { get; set; }
        // G11.4 Advanced integrations (collapsed by default in UI)
        public bool OscEnabled { get; set; }
        public int OscPort { get; set; } = 9000;
        public bool OpenRgbEnabled { get; set; }
        public int OpenRgbPort { get; set; } = 6743;
        public bool GameBarCompatibility { get; set; }
    }

    public sealed class NetworkStatusDto
    {
        public NetworkConfigDto Config { get; set; } = new();
        public bool EngineRunning { get; set; }
        public bool DsuRunning { get; set; }
        public bool DsxRunning { get; set; }
        public string DsxError { get; set; } = "";
        public int SunshineActiveDevices { get; set; }
        public bool OscRunning { get; set; }
        public bool OpenRgbRunning { get; set; }
        public string GameBarDiagnostics { get; set; } = "";
        public bool VjoyAvailable { get; set; }
        public string VjoyStatus { get; set; } = "";
    }

    public sealed partial class NexusEngineHost
    {
        private readonly GameBarIntegration _gameBar = new();

        public NetworkStatusDto GetNetworkStatus(int slot = 0)
        {
            slot = ClampSlot(slot);

            int sunshineCount = 0;
            try
            {
                foreach (var c in ListControllers())
                {
                    if ((c.DeviceType ?? "").Contains("Sunshine", StringComparison.OrdinalIgnoreCase) ||
                        (c.DisplayName ?? "").Contains("Sunshine", StringComparison.OrdinalIgnoreCase) ||
                        (c.DisplayName ?? "").Contains("Moonlight", StringComparison.OrdinalIgnoreCase))
                    {
                        sunshineCount++;
                    }
                }
            }
            catch { }

            string gameBarDiag = "";
            try
            {
                gameBarDiag = _gameBar.GetGameBarStateDiagnostics() ?? "";
            }
            catch (Exception ex)
            {
                gameBarDiag = ex.Message;
            }

            (bool vjoyOk, string vjoyText) = ProbeVjoyStatus();

            var cfg = new NetworkConfigDto
            {
                Slot = slot,
                DsuEnabled = Global.isUsingUDPServer(),
                DsuPort = Global.getUDPServerPortNum(),
                DsuListenAddress = Global.getUDPServerListenAddress() ?? "127.0.0.1",
                DsuSmoothingEnabled = Global.UseUDPSeverSmoothing,
                DsuSmoothingMinCutoff = Global.UDPServerSmoothingMincutoff,
                DsuSmoothingBeta = Global.UDPServerSmoothingBeta,
                DsxEnabled = Global.IsUsingDSXUDPServer(),
                DsxPort = Global.GetDSXUDPServerPortNum(),
                DsxListenAddress = Global.GetDSXUDPServerListenAddress() ?? DSXUdpServer.DEFAULT_LISTEN_ADDRESS,
                SunshineBridgeEnabled = Global.DeviceOptions.SunshineControllerBridgeEnabled,
                UseMoonlight = Global.UseMoonlight,
                UseAdvancedMoonlight = Global.UseAdvancedMoonlight,
                OscEnabled = Global.isUsingOSCServer(),
                OscPort = Global.getOSCServerPortNum(),
                OpenRgbEnabled = Global.openRGBSyncEnabled,
                OpenRgbPort = Global.openRGBServerPort,
                GameBarCompatibility = slot < Global.GameBarControllerCompatibility.Length && Global.GameBarControllerCompatibility[slot],
            };

            bool running = IsRunning;
            return new NetworkStatusDto
            {
                Config = cfg,
                EngineRunning = running,
                DsuRunning = running && cfg.DsuEnabled,
                DsxRunning = _service?.DSXUDPServerRunning == true,
                DsxError = _service?.DSXUDPServerError ?? "",
                SunshineActiveDevices = sunshineCount,
                OscRunning = _service?.oscListener != null,
                OpenRgbRunning = OpenRGBServer.Instance.IsRunning,
                GameBarDiagnostics = gameBarDiag,
                VjoyAvailable = vjoyOk,
                VjoyStatus = vjoyText,
            };
        }

        public NetworkStatusDto SetNetworkConfig(int slot, NetworkConfigDto dto)
        {
            if (dto == null) throw new ArgumentNullException(nameof(dto));
            slot = ClampSlot(slot);

            // Validate endpoints before mutating global state
            int dsuPort = Math.Clamp(dto.DsuPort <= 0 ? 26760 : dto.DsuPort, 1, 65535);
            string dsuAddr = string.IsNullOrWhiteSpace(dto.DsuListenAddress) ? "127.0.0.1" : dto.DsuListenAddress.Trim();
            if (!IPAddress.TryParse(dsuAddr, out _))
                throw new ArgumentException($"Dirección DSU no válida: {dsuAddr}");

            int dsxPort = Math.Clamp(dto.DsxPort <= 0 ? DSXUdpServer.DEFAULT_PORT : dto.DsxPort, 1, 65535);
            string dsxAddr = string.IsNullOrWhiteSpace(dto.DsxListenAddress) ? DSXUdpServer.DEFAULT_LISTEN_ADDRESS : dto.DsxListenAddress.Trim();
            if (!DSXUdpServer.TryValidateEndpoint(dsxPort, dsxAddr, out _, out string dsxValidationError))
                throw new ArgumentException(dsxValidationError);

            int oscPort = Math.Clamp(dto.OscPort <= 0 ? 9000 : dto.OscPort, 1, 65535);
            int openRgbPort = Math.Clamp(dto.OpenRgbPort <= 0 ? 6743 : dto.OpenRgbPort, 1, 65535);

            bool dsuChanged =
                Global.isUsingUDPServer() != dto.DsuEnabled ||
                Global.getUDPServerPortNum() != dsuPort ||
                !string.Equals(Global.getUDPServerListenAddress(), dsuAddr, StringComparison.OrdinalIgnoreCase);

            bool dsxChanged =
                Global.IsUsingDSXUDPServer() != dto.DsxEnabled ||
                Global.GetDSXUDPServerPortNum() != dsxPort ||
                !string.Equals(Global.GetDSXUDPServerListenAddress(), dsxAddr, StringComparison.OrdinalIgnoreCase);

            bool oscChanged =
                Global.isUsingOSCServer() != dto.OscEnabled ||
                Global.getOSCServerPortNum() != oscPort;

            bool openRgbChanged =
                Global.openRGBSyncEnabled != dto.OpenRgbEnabled ||
                Global.openRGBServerPort != openRgbPort;

            // Apply DSU/Cemuhook settings
            Global.setUsingUDPServer(dto.DsuEnabled);
            Global.setUDPServerPort(dsuPort);
            Global.setUDPServerListenAddress(dsuAddr);
            Global.UseUDPSeverSmoothing = dto.DsuSmoothingEnabled;
            Global.UDPServerSmoothingMincutoff = Math.Clamp(dto.DsuSmoothingMinCutoff, 0.01, 20.0);
            Global.UDPServerSmoothingBeta = Math.Clamp(dto.DsuSmoothingBeta, 0.0, 5.0);

            // Apply DSX UDP settings
            Global.SetUsingDSXUDPServer(dto.DsxEnabled);
            Global.SetDSXUDPServerPort(dsxPort);
            Global.SetDSXUDPServerListenAddress(dsxAddr);

            // Apply Sunshine / Moonlight settings
            Global.DeviceOptions.SunshineControllerBridgeEnabled = dto.SunshineBridgeEnabled;
            Global.UseMoonlight = dto.UseMoonlight;
            Global.UseAdvancedMoonlight = dto.UseAdvancedMoonlight;

            // Apply OSC & OpenRGB
            Global.setUsingOSCServer(dto.OscEnabled);
            Global.setOSCServerPort(oscPort);
            Global.openRGBSyncEnabled = dto.OpenRgbEnabled;
            Global.openRGBServerPort = openRgbPort;

            // Apply Game Bar compatibility for slot
            if (slot < Global.GameBarControllerCompatibility.Length)
            {
                Global.GameBarControllerCompatibility[slot] = dto.GameBarCompatibility;
            }

            Global.Save();

            // Apply live transitions when engine is running
            if (_service?.running == true)
            {
                if (dsuChanged)
                {
                    try
                    {
                        _service.ChangeUDPStatus(false);
                        if (dto.DsuEnabled) _service.ChangeUDPStatus(true);
                    }
                    catch (Exception ex) { _lastError = ex.Message; }
                }

                if (dsxChanged)
                {
                    try
                    {
                        _service.ChangeDSXUDPStatus(false);
                        if (dto.DsxEnabled) _service.ChangeDSXUDPStatus(true);
                    }
                    catch (Exception ex) { _lastError = ex.Message; }
                }

                if (oscChanged)
                {
                    try
                    {
                        _service.ChangeOSCListenerStatus(false);
                        _service.ChangeOSCSenderStatus(false);
                        if (dto.OscEnabled)
                        {
                            _service.ChangeOSCListenerStatus(true);
                            _service.ChangeOSCSenderStatus(true);
                        }
                    }
                    catch (Exception ex) { _lastError = ex.Message; }
                }

                if (openRgbChanged)
                {
                    try
                    {
                        OpenRGBServer.Instance.Stop();
                        if (dto.OpenRgbEnabled) OpenRGBServer.Instance.Start(openRgbPort);
                    }
                    catch (Exception ex) { _lastError = ex.Message; }
                }
            }

            return GetNetworkStatus(slot);
        }

        public object TriggerGameBar()
        {
            string res = _gameBar.OpenGameBar() ?? "";
            return new
            {
                ok = true,
                result = res,
                diagnostics = _gameBar.GetGameBarStateDiagnostics() ?? ""
            };
        }

        private static (bool available, string status) ProbeVjoyStatus()
        {
            try
            {
                var vj = new VJoy();
                bool enabled = vj.vJoyEnabled();
                if (!enabled)
                    return (false, "Driver vJoy instalado pero desactivado");

                VjdStat st1 = vj.GetVJDStatus(1);
                return (true, $"vJoy activo (dispositivo #1: {st1})");
            }
            catch (DllNotFoundException)
            {
                return (false, "vJoy no instalado (opcional para ejes extra de volante)");
            }
            catch (BadImageFormatException)
            {
                return (false, "vJoy arquitectura incompatible (requiere x64)");
            }
            catch (Exception ex)
            {
                return (false, $"vJoy no disponible: {ex.Message}");
            }
        }
    }
}
