// Non-WPF LightbarMacro data model extracted from DS4Windows Nexus v1.0.2.
// SPDX-License-Identifier: GPL-3.0-or-later

using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Text;
using DS4Windows;

namespace DS4WinWPF.DS4Forms.ViewModels
{
    public enum LightbarMacroTrigger
    {
        Press,
        Release
    }

    public class LightbarMacroElement(DS4Color color, uint length)
    {
        public DS4Color Color { get; init; } = color;
        public uint Length { get; init; } = length;

        public override string ToString() => $"{Color}, {Length} ms";

        public override bool Equals(object obj)
        {
            if (obj is not LightbarMacroElement casted) return false;
            return casted.Color.Equals(Color) && casted.Length.Equals(Length);
        }

        public override int GetHashCode()
        {
            unchecked
            {
                int hash = 17;
                hash = hash * 23 + Color.GetHashCode();
                hash = hash * 23 + Length.GetHashCode();
                return hash;
            }
        }
    }

    public class LightbarMacro
    {
        private bool _active;
        public bool Active
        {
            get => _active;
            set { _active = value; ActiveChanged?.Invoke(this, EventArgs.Empty); }
        }
        public event EventHandler ActiveChanged;

        public ObservableCollection<LightbarMacroElement> Macro { get; set; }

        private LightbarMacroTrigger _trigger;
        public LightbarMacroTrigger Trigger
        {
            get => _trigger;
            set { _trigger = value; TriggerChanged?.Invoke(this, EventArgs.Empty); }
        }
        public event EventHandler TriggerChanged;

        private bool _cancelCurrent;
        public bool CancelCurrent
        {
            get => _cancelCurrent;
            set { _cancelCurrent = value; CancelCurrentChanged?.Invoke(this, EventArgs.Empty); }
        }
        public event EventHandler CancelCurrentChanged;

        public LightbarMacro()
        {
            Active = false;
            Macro = [];
            Trigger = LightbarMacroTrigger.Press;
            CancelCurrent = false;
        }

        public LightbarMacro(string macroString) => Parse(macroString);

        public LightbarMacro(bool active, LightbarMacroElement[] macro, LightbarMacroTrigger trigger, bool cancelCurrent)
        {
            Active = active;
            Trigger = trigger;
            Macro = new ObservableCollection<LightbarMacroElement>(macro);
            CancelCurrent = cancelCurrent;
        }

        public string Compile()
        {
            var sb = new StringBuilder();
            sb.Append(Active.ToString()).Append('/');
            bool firstAppended = false;
            foreach (var element in Macro)
            {
                if (firstAppended) sb.Append(';');
                else firstAppended = true;
                sb.Append(element.Color.red).Append(',')
                  .Append(element.Color.green).Append(',')
                  .Append(element.Color.blue).Append(':')
                  .Append(element.Length);
            }
            sb.Append('/').Append(Trigger.ToString()).Append('/').Append(CancelCurrent.ToString());
            return sb.ToString();
        }

        public void Parse(string macro)
        {
            var parsed = GetMacroFromString(macro);
            Active = parsed.Active;
            Macro = parsed.Macro;
            Trigger = parsed.Trigger;
            CancelCurrent = parsed.CancelCurrent;
        }

        public static LightbarMacro GetMacroFromString(string macro)
        {
            var fieldSplit = macro.Split('/');
            if (fieldSplit.Length is < 3 or > 4)
                throw new ArgumentException($"Invalid lightbar macro format: {macro}");

            bool oldFormat = fieldSplit.Length == 3;
            if (!bool.TryParse(fieldSplit[0], out var active))
                throw new ArgumentException("Invalid lightbar macro active flag.");

            var macroSplit = fieldSplit[1].Split(';');
            List<LightbarMacroElement> macroList = [];
            foreach (var macroElement in macroSplit)
            {
                if (string.IsNullOrEmpty(macroElement)) return new LightbarMacro();
                var elementSplit = macroElement.Split(':');
                DS4Color parsedColor = new();
                if (!DS4Color.TryParse(elementSplit[0], ref parsedColor) || !uint.TryParse(elementSplit[1], out var parsedLength))
                    throw new ArgumentException("Invalid lightbar macro element.");
                macroList.Add(new LightbarMacroElement(parsedColor, parsedLength));
            }

            Enum.TryParse<LightbarMacroTrigger>(fieldSplit[2], out var trigger);
            bool cancel = oldFormat || (bool.TryParse(fieldSplit[3], out var c) ? c : throw new ArgumentException("Invalid cancel flag."));
            return new LightbarMacro(active, macroList.ToArray(), trigger, cancel);
        }
    }
}
