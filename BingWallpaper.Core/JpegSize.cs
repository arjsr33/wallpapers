public readonly record struct JpegSize(int Width, int Height)
{
    public bool Is4K => Width >= 3840 && Height >= 2160;
    public override string ToString() => $"{Width}x{Height}";

    // Read the JPEG frame dimensions without loading a multi-megabyte bitmap into memory.
    public static JpegSize? Read(string path)
    {
        using var file = File.OpenRead(path);
        if (file.Length < 10_000)
        {
            return null;
        }

        file.Seek(-2, SeekOrigin.End);
        if (file.ReadByte() != 0xFF || file.ReadByte() != 0xD9)
        {
            return null; // Incomplete download.
        }

        file.Position = 0;
        return ReadHeader(file);
    }

    internal static JpegSize? ReadHeader(Stream file)
    {
        int ReadWord() => (file.ReadByte() << 8) | file.ReadByte();
        if (ReadWord() != 0xFFD8) return null;
        while (file.ReadByte() == 0xFF)
        {
            int marker;
            do { marker = file.ReadByte(); } while (marker == 0xFF);
            if (marker is -1 or 0xDA or 0xD9)
            {
                break;
            }

            var length = ReadWord();
            if (length < 2 || file.Position + length - 2 > file.Length)
            {
                break;
            }

            // Start of frame markers (including baseline and progressive JPEG).
            if (marker is >= 0xC0 and <= 0xCF and not (0xC4 or 0xC8 or 0xCC))
            {
                if (length < 11)
                {
                    break;
                }
                file.ReadByte(); // Sample precision.
                int height = ReadWord(), width = ReadWord();
                return width > 0 && height > 0 ? new JpegSize(width, height) : null;
            }

            file.Position += length - 2;
        }
        return null;
    }
}
