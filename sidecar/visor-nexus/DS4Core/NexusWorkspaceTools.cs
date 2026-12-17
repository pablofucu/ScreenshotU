// Nexus modifications © EmuCores 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.RegularExpressions;
using System.Xml.Linq;
namespace DS4Windows;

internal sealed record NexusProfileDifference(string Setting, string Before, string After);
internal static class NexusProfileReview
{
    internal static IReadOnlyList<NexusProfileDifference> Compare(XDocument before, XDocument after)
    {
        var a = Flatten(before); var b = Flatten(after);
        return a.Keys.Union(b.Keys).OrderBy(x => x, StringComparer.Ordinal).Where(k => a.GetValueOrDefault(k) != b.GetValueOrDefault(k))
            .Select(k => new NexusProfileDifference(k, a.GetValueOrDefault(k, "(Not Set)"), b.GetValueOrDefault(k, "(Not Set)"))).ToArray();
    }
    private static Dictionary<string,string> Flatten(XDocument document)
    {
        if (document.Root?.Name != "DS4Windows") throw new ArgumentException("Select a DS4Windows profile.");
        var values = new Dictionary<string,string>();
        void Walk(XElement e, string path, int depth=0)
        {
            if(depth>64 || values.Count>20000)throw new ArgumentException("Profile is too complex to compare safely.");
            foreach (var a in e.Attributes().Where(a => !a.IsNamespaceDeclaration)) values[path + " / @" + a.Name.LocalName] = a.Value;
            if (!e.HasElements) values[path] = e.Value.Trim();
            foreach (var group in e.Elements().GroupBy(x => x.Name))
            {
                int i=0; int count=group.Count();
                foreach (var child in group) Walk(child, path + (path.Length==0 ? "" : " / ") + child.Name.LocalName + (count>1 ? $" [{++i}]" : ""),depth+1);
            }
        }
        Walk(document.Root, ""); return values;
    }
    internal static string Risks(XDocument document)
    {
        bool programs = document.Descendants().Any(e => Regex.IsMatch(e.Name.LocalName, "Program|Launch|Argument|Executable", RegexOptions.IgnoreCase) && !string.IsNullOrWhiteSpace(e.Value));
        bool actions = !string.IsNullOrWhiteSpace(document.Root?.Element("ProfileActions")?.Value);
        return (programs ? "Contains program/launch settings. Review their paths before use. " : "") +
            (actions ? "References shared special actions; their definitions live separately in Actions.xml. " : "") +
            "Macros, toggles and modifier mappings should be reviewed before applying a shared profile.";
    }
}

internal sealed class NexusSetupMeasurement
{
    uint? packet;
    internal int Samples { get; private set; }
    internal double LeftPeak { get; private set; }
    internal double RightPeak { get; private set; }
    internal double GyroPeak { get; private set; }
    internal bool Ready => Samples >= 60 && LeftPeak <= 25 && RightPeak <= 25;
    internal void Add(uint id, byte lx, byte ly, byte rx, byte ry, double yaw, double pitch, double roll)
    {
        if (id == packet) return; packet=id; Samples++;
        LeftPeak=Math.Max(LeftPeak,NexusHealthCapture.Offset(lx,ly));RightPeak=Math.Max(RightPeak,NexusHealthCapture.Offset(rx,ry));
        if (double.IsFinite(yaw) && double.IsFinite(pitch) && double.IsFinite(roll)) GyroPeak=Math.Max(GyroPeak,Math.Sqrt(yaw*yaw+pitch*pitch+roll*roll));
    }
    internal int LeftSuggested => Suggest(LeftPeak);
    internal int RightSuggested => Suggest(RightPeak);
    internal static int Suggest(double percent) => (int)Math.Clamp(Math.Ceiling((Math.Max(0,percent)+1.5)*127.5/100),2,35);
    internal static double Preview(byte x, byte y, int rawDeadzone)
    {
        double input=NexusHealthCapture.Offset(x,y)/100, dz=Math.Clamp(rawDeadzone,0,126)/127.5;
        return input<=dz ? 0 : Math.Clamp((input-dz)/(1-dz),0,1)*100;
    }
    internal static XDocument Apply(XDocument source, int left, int right)
    {
        var copy=new XDocument(source);
        if(copy.Root?.Name!="DS4Windows")throw new ArgumentException("Invalid profile.");
        foreach(var pair in new[]{("LSDeadZone",left),("RSDeadZone",right)})
        {
            copy.Root.Elements(pair.Item1).Remove();copy.Root.Add(new XElement(pair.Item1,Math.Clamp(pair.Item2,0,35)));
        }
        // The recommendation and preview use radial math. Preserve outer/anti-deadzone settings.
        foreach(string axis in new[]{"LSDeadZoneType","RSDeadZoneType"}) {copy.Root.Elements(axis).Remove();copy.Root.Add(new XElement(axis,"Radial"));}
        return copy;
    }
}

internal sealed record NexusLibraryPreset(string Id,string Name,string Category,string Hardware,string Description,int Immersion=-1,int Deadzone=-1)
{
    public override string ToString()=>Name;
    internal XDocument Create()
    {
        var doc=new XDocument(new XElement("DS4Windows",new XElement("OutputContDevice","Xbox 360"),new XElement("DinputOnly",false),
            new XElement("AudioHaptics",new XElement("Enabled",false),new XElement("NexusDefaultsVersion",1)),new XElement("TriggerLab",new XElement("Enabled",false))));
        if(Immersion>=0)
        {
            NexusImmersionPreset.All[Immersion].Apply(doc,"");
            doc.Root.Element("AudioHaptics").SetElementValue("Source","SystemAudio");doc.Root.Element("AudioHaptics").SetElementValue("NexusDefaultsVersion",1);
        }
        if(Deadzone>=0)doc=NexusSetupMeasurement.Apply(doc,Deadzone,Deadzone);
        return doc;
    }
}
internal static class NexusPresetLibrary
{
    internal static readonly NexusLibraryPreset[] All = {
        new("compatibility","Controller Compatibility","General","Any registered Nexus input","Xbox 360 output, standard controls, audio haptics and local adaptive triggers off. Requires ready virtual output support."),
        new("precision","Precision Sticks","General","Any registered Nexus input","Small radial software deadzones. Measure your controller first; this setting cannot repair stick wear.",Deadzone:4),
        new("gentle","Gentle Immersion","Feedback","DualSense / DualSense Edge","Subtle system-audio grip detail and soft local trigger resistance. Game-specific telemetry is not used.",0),
        new("road","Road Texture","Racing Audio","DualSense / DualSense Edge","Audio-driven road texture and local trigger vibration. This does not read braking, ABS or wheel-slip telemetry.",1),
        new("action","Light Action","Action Audio","DualSense / DualSense Edge","Audio-driven grip detail with an early trigger break. Edge requires long trigger travel. Effects are local while the profile is active.",2)
    };
}

internal sealed class NexusInputTimeline
{
    readonly Dictionary<string,bool> previous=new();
    readonly Queue<string> lines=new();
    internal IReadOnlyList<string> Lines=>lines.ToArray();
    internal bool Add(string lane,string control,bool down,long milliseconds)
    {
        string key=lane+" / "+control;
        if(!previous.TryGetValue(key,out bool prior)) {previous[key]=down;if(!down)return false;}
        else if(prior==down)return false;
        previous[key]=down;lines.Enqueue($"{milliseconds,7} ms · {key} {(down?"↓":"↑")}");while(lines.Count>100)lines.Dequeue();return true;
    }
}
