namespace Nexus.Viiper;

public readonly record struct StandardFeedback(byte Large, byte Small, bool MotorsUpdated,
    bool ColorUpdated, bool BlinkUpdated, byte Red, byte Green, byte Blue, byte FlashOn, byte FlashOff)
{
    public static StandardFeedback Decode(string name, byte[] packet)
    {
        if (packet.Length != GamepadContract.Get(name).FeedbackBytes) throw new InvalidDataException("Wrong upstream feedback packet size.");
        return name switch
        {
            "xbox360" => new(packet[0], packet[1], true, false, false, 0, 0, 0, 0, 0),
            "dualshock4" => new(packet[2], packet[1], (packet[0] & 1) != 0, (packet[0] & 2) != 0,
                (packet[0] & 4) != 0, packet[3], packet[4], packet[5], packet[6], packet[7]),
            _ => new(packet[1], packet[0], true, true, false, packet[2], packet[3], packet[4], 0, 0)
        };
    }
}
