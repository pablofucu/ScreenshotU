// Perceptual color math for VisorNexusEngine lightbar:
// Oklab / OKLCH with gamut clamping, CIE 1931 perceptual brightness, and white-point warmth calibration.
// Pure, allocation-free helpers safe to call at 60 Hz across 8 slots.
// SPDX-License-Identifier: GPL-3.0-or-later

using System;

namespace VisorNexusEngine.Ipc
{
    public readonly struct Oklab
    {
        public readonly float L;
        public readonly float A;
        public readonly float B;

        public Oklab(float l, float a, float b)
        {
            L = l;
            A = a;
            B = b;
        }
    }

    public static class LightbarColorMath
    {
        public static float SrgbToLinear(byte c)
        {
            float x = c / 255f;
            return x <= 0.04045f ? x / 12.92f : MathF.Pow((x + 0.055f) / 1.055f, 2.4f);
        }

        public static byte LinearToSrgbByte(float x)
        {
            x = Math.Clamp(x, 0f, 1f);
            float s = x <= 0.0031308f ? 12.92f * x : 1.055f * MathF.Pow(x, 1f / 2.4f) - 0.055f;
            return (byte)Math.Clamp((int)MathF.Round(s * 255f), 0, 255);
        }

        public static Oklab LinearRgbToOklab(float r, float g, float b)
        {
            float l = 0.4122214708f * r + 0.5363325363f * g + 0.0514459929f * b;
            float m = 0.2119034982f * r + 0.6806995451f * g + 0.1073969566f * b;
            float s = 0.0883024619f * r + 0.2817188376f * g + 0.6299787005f * b;

            float l_ = MathF.Cbrt(Math.Max(0f, l));
            float m_ = MathF.Cbrt(Math.Max(0f, m));
            float s_ = MathF.Cbrt(Math.Max(0f, s));

            return new Oklab(
                0.2104542553f * l_ + 0.7936177850f * m_ - 0.0040720468f * s_,
                1.9779984951f * l_ - 2.4285922050f * m_ + 0.4505937099f * s_,
                0.0259040371f * l_ + 0.7827717662f * m_ - 0.8086757660f * s_);
        }

        public static (float R, float G, float B) OklabToLinearRgb(Oklab c)
        {
            float l_ = c.L + 0.3963377774f * c.A + 0.2158037573f * c.B;
            float m_ = c.L - 0.1055613458f * c.A - 0.0638541728f * c.B;
            float s_ = c.L - 0.0894841775f * c.A - 1.2914855480f * c.B;

            float l = l_ * l_ * l_;
            float m = m_ * m_ * m_;
            float s = s_ * s_ * s_;

            return (
                +4.0767416621f * l - 3.3077115913f * m + 0.2309699292f * s,
                -1.2684380046f * l + 2.6097574011f * m - 0.3413193965f * s,
                -0.0041960863f * l - 0.7034186147f * m + 1.7076147010f * s);
        }

        public static (float L, float C, float HueRad) SrgbToOklch(byte r, byte g, byte b)
        {
            var lab = LinearRgbToOklab(SrgbToLinear(r), SrgbToLinear(g), SrgbToLinear(b));
            float c = MathF.Sqrt(lab.A * lab.A + lab.B * lab.B);
            float h = MathF.Atan2(lab.B, lab.A);
            return (lab.L, c, h);
        }

        /// <summary>Reduces chroma via 8-step bisection until inside [0, 1] linear RGB gamut while preserving L and hue.</summary>
        public static (float R, float G, float B) OklchToLinearRgbGamutClamped(float L, float C, float hueRad)
        {
            L = Math.Clamp(L, 0f, 1f);
            C = Math.Max(0f, C);
            float cosH = MathF.Cos(hueRad), sinH = MathF.Sin(hueRad);
            var rgb = OklabToLinearRgb(new Oklab(L, C * cosH, C * sinH));
            if (InGamut(rgb))
            {
                return (Math.Clamp(rgb.R, 0f, 1f), Math.Clamp(rgb.G, 0f, 1f), Math.Clamp(rgb.B, 0f, 1f));
            }

            float lo = 0f, hi = C;
            for (int i = 0; i < 8; i++)
            {
                float mid = 0.5f * (lo + hi);
                var t = OklabToLinearRgb(new Oklab(L, mid * cosH, mid * sinH));
                if (InGamut(t))
                {
                    lo = mid;
                    rgb = t;
                }
                else
                {
                    hi = mid;
                }
            }
            return (Math.Clamp(rgb.R, 0f, 1f), Math.Clamp(rgb.G, 0f, 1f), Math.Clamp(rgb.B, 0f, 1f));
        }

        private static bool InGamut((float R, float G, float B) c)
            => c.R >= -0.001f && c.R <= 1.001f
            && c.G >= -0.001f && c.G <= 1.001f
            && c.B >= -0.001f && c.B <= 1.001f;

        public static (float R, float G, float B) LerpLinearViaOklab(
            (float R, float G, float B) a,
            (float R, float G, float B) b,
            float t)
        {
            t = Math.Clamp(t, 0f, 1f);
            var oa = LinearRgbToOklab(a.R, a.G, a.B);
            var ob = LinearRgbToOklab(b.R, b.G, b.B);
            var m = new Oklab(
                oa.L + (ob.L - oa.L) * t,
                oa.A + (ob.A - oa.A) * t,
                oa.B + (ob.B - oa.B) * t);
            var r = OklabToLinearRgb(m);
            return (Math.Clamp(r.R, 0f, 1f), Math.Clamp(r.G, 0f, 1f), Math.Clamp(r.B, 0f, 1f));
        }

        public static (byte R, byte G, byte B) LerpSrgbViaOklab(
            (byte R, byte G, byte B) a,
            (byte R, byte G, byte B) b,
            float t)
        {
            var la = (SrgbToLinear(a.R), SrgbToLinear(a.G), SrgbToLinear(a.B));
            var lb = (SrgbToLinear(b.R), SrgbToLinear(b.G), SrgbToLinear(b.B));
            var lm = LerpLinearViaOklab(la, lb, t);
            return (LinearToSrgbByte(lm.R), LinearToSrgbByte(lm.G), LinearToSrgbByte(lm.B));
        }

        /// <summary>CIE 1931 perceptual lightness curve: brightness [10..100] -> linear PWM scale [~0.011..1.0].</summary>
        public static float PerceptualBrightnessToLinear(int brightness)
        {
            float L = Math.Clamp(brightness, 10, 100);
            if (L <= 8f) return L / 903.3f;
            float f = (L + 16f) / 116f;
            return f * f * f;
        }

        /// <summary>
        /// Converts an sRGB input into linear LED drive values.
        /// When boostPeak is true (atmos/harmony/rainbow/flashes), normalizes to the peak channel for vivid LEDs.
        /// When boostPeak is false (user custom colors), preserves intentional dark/mid tones.
        /// </summary>
        public static (float R, float G, float B) ToLinearLed(byte r, byte g, byte b, bool boostPeak)
        {
            byte max = Math.Max(r, Math.Max(g, b));
            if (max == 0) return (0f, 0f, 0f);

            if (boostPeak)
            {
                float nr = r / (float)max;
                float ng = g / (float)max;
                float nb = b / (float)max;
                return (MathF.Pow(nr, 2.2f), MathF.Pow(ng, 2.2f), MathF.Pow(nb, 2.2f));
            }

            return (SrgbToLinear(r), SrgbToLinear(g), SrgbToLinear(b));
        }

        /// <summary>Applies subtle white-point warmth calibration ([-20..+20], positive = warmer).</summary>
        public static (float R, float G, float B) ApplyWhiteWarmth(float r, float g, float b, int whiteWarmth)
        {
            int clamped = Math.Clamp(whiteWarmth, -20, 20);
            if (clamped == 0) return (r, g, b);

            float w = clamped / 20f;
            float rGain = 1f + 0.08f * w;
            float gGain = 1f - 0.02f * w;
            float bGain = 1f - 0.14f * w;
            float maxGain = MathF.Max(rGain, MathF.Max(gGain, bGain));
            if (maxGain > 1f)
            {
                rGain /= maxGain;
                gGain /= maxGain;
                bGain /= maxGain;
            }

            return (
                Math.Clamp(r * rGain, 0f, 1f),
                Math.Clamp(g * gGain, 0f, 1f),
                Math.Clamp(b * bGain, 0f, 1f));
        }

        /// <summary>Clean flash wave: starts at 0, reaches exactly `pulses` crests at 1.0, ends at 0.</summary>
        public static double FlashPulseWave(double frac, int pulses)
        {
            frac = Math.Clamp(frac, 0.0, 1.0);
            int p = Math.Max(1, pulses);
            return 0.5 - 0.5 * Math.Cos(frac * p * 2.0 * Math.PI);
        }
    }
}
