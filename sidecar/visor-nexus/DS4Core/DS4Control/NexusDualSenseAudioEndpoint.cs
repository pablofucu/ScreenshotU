// DS4Windows Nexus modifications, 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
using NAudio.CoreAudioApi;
using NAudio.CoreAudioApi.Interfaces;

namespace DS4Windows;

internal static class NexusDualSenseAudioEndpoint
{
    private static readonly PropertyKey ContainerKey = new(new Guid("8c7ed206-3f8a-4827-b3ab-ae9e1faefc6c"), 2);

    internal static Guid ControllerContainer(DS4Device device)
    {
        string path = device?.HidDevice?.DevicePath;
        if (string.IsNullOrWhiteSpace(path)) return Guid.Empty;
        string id = path.StartsWith(@"\\?\", StringComparison.Ordinal) ? path[4..] : path;
        int suffix = id.LastIndexOf("#{", StringComparison.Ordinal);
        if (suffix >= 0) id = id[..suffix];
        id = id.Replace('#', '\\');
        for (int depth = 0; depth < 8 && !string.IsNullOrWhiteSpace(id); depth++)
        {
            if (!ConfigurationManagerHidHideDeviceNodeTree.Instance.TryGetNode(id, out var node)) break;
            if (node.ContainerId != Guid.Empty && node.ContainerId != HidHideDeviceIdentity.SystemContainerId)
                return node.ContainerId;
            id = node.ParentInstanceId;
        }
        return Guid.Empty;
    }

    internal static Guid EndpointContainer(MMDevice endpoint)
    {
        try
        {
            if (Guid.TryParse(endpoint.Properties[ContainerKey]?.Value?.ToString(), out var value) && value != Guid.Empty)
                return value;
        }
        catch { }
        try
        {
            string id = endpoint.Properties[PropertyKeys.PKEY_Device_InstanceId]?.Value?.ToString();
            for (int depth = 0; depth < 8 && !string.IsNullOrWhiteSpace(id); depth++)
            {
                if (!ConfigurationManagerHidHideDeviceNodeTree.Instance.TryGetNode(id, out var node)) break;
                if (node.ContainerId != Guid.Empty && node.ContainerId != HidHideDeviceIdentity.SystemContainerId)
                    return node.ContainerId;
                id = node.ParentInstanceId;
            }
        }
        catch { }
        return Guid.Empty;
    }

    // Some Windows audio endpoints expose a software-node container first.
    // Match the physical USB ancestor as well, without guessing by display name.
    private static bool HasContainer(MMDevice endpoint, Guid expected)
    {
        if (expected == Guid.Empty || expected == HidHideDeviceIdentity.SystemContainerId) return false;
        if (EndpointContainer(endpoint) == expected) return true;
        try
        {
            string id = endpoint.Properties[PropertyKeys.PKEY_Device_InstanceId]?.Value?.ToString();
            for (int depth = 0; depth < 12 && !string.IsNullOrWhiteSpace(id); depth++)
            {
                if (!ConfigurationManagerHidHideDeviceNodeTree.Instance.TryGetNode(id, out var node)) break;
                if (node.ContainerId == expected) return true;
                id = node.ParentInstanceId;
            }
        }
        catch { }
        return false;
    }

    internal static MMDevice Find(DS4Device device, string requested)
    {
        using var enumerator = new MMDeviceEnumerator();
        Guid container = ControllerContainer(device);
        string matchedFailure = null;
        foreach (MMDevice endpoint in enumerator.EnumerateAudioEndPoints(DataFlow.Render, DeviceState.Active))
        {
            bool keep = false;
            try
            {
                bool selected = string.Equals(endpoint.ID, requested, StringComparison.OrdinalIgnoreCase);
                bool matches = container != Guid.Empty ? HasContainer(endpoint, container) :
                    NexusFeedbackPolicy.MatchesUsbEndpoint(container, EndpointContainer(endpoint), selected) &&
                    DualSenseAudioPassthrough.IsDualSenseEndpoint(endpoint);
                if (!matches) continue;
                // Container identity identifies the physical controller even
                // when its playback device has been renamed in Windows.
                int channels = endpoint.AudioClient.MixFormat.Channels;
                if (channels < 4)
                {
                    matchedFailure = $"The matching USB endpoint '{endpoint.FriendlyName}' exposes {channels} audio channels; grip haptics require four. Check its Windows playback format and reconnect. Trigger and lightbar tests do not use this audio endpoint.";
                    continue;
                }
                keep = true;
                return endpoint;
            }
            catch (Exception error) { matchedFailure ??= "USB audio endpoint query failed: " + error.Message; }
            finally { if (!keep) endpoint.Dispose(); }
        }
        throw new InvalidOperationException(matchedFailure ??
            "No active USB audio endpoint matches this DualSense/Edge. Enable its physical Windows playback device and reconnect. If Windows cannot identify its container, select its speaker endpoint in Overview. Trigger and lightbar tests are independent of this endpoint.");
    }
}
