using System;
using System.IO;
using System.Runtime.InteropServices;

// Build tool only. Use the same entry points, shader model and optimization as the original renderer.
static unsafe class CompileShaders
{
    [DllImport("d3dcompiler_47.dll", ExactSpelling = true)]
    static extern int D3DCompile(byte[] source, IntPtr size, string name, IntPtr macros, IntPtr include,
        string entry, string profile, uint flags, uint flags2, out IntPtr blob, out IntPtr errors);

    static IntPtr Data(IntPtr blob) => ((delegate* unmanaged[Stdcall]<IntPtr, IntPtr>)(*(void***)blob)[3])(blob);
    static int Length(IntPtr blob) => (int)((delegate* unmanaged[Stdcall]<IntPtr, IntPtr>)(*(void***)blob)[4])(blob);

    static void Compile(byte[] source, string entry, string profile, string output)
    {
        int hr = D3DCompile(source, (IntPtr)source.Length, "cat.hlsl", IntPtr.Zero, IntPtr.Zero,
            entry, profile, 1 << 15, 0, out var code, out var errors);
        try
        {
            if (hr < 0) throw new InvalidOperationException(errors != IntPtr.Zero
                ? Marshal.PtrToStringAnsi(Data(errors)) : "D3DCompile: " + hr.ToString("X8"));
            var bytes = new byte[Length(code)];
            Marshal.Copy(Data(code), bytes, 0, bytes.Length);
            File.WriteAllBytes(Path.Combine(output, entry + ".cso"), bytes);
        }
        finally
        {
            if (errors != IntPtr.Zero) Marshal.Release(errors);
            if (code != IntPtr.Zero) Marshal.Release(code);
        }
    }

    static int Main(string[] args)
    {
        try
        {
            var source = File.ReadAllBytes(args[0]);
            Compile(source, "vs", "vs_4_0", args[1]);
            Compile(source, "fs", "ps_4_0", args[1]);
            return 0;
        }
        catch (Exception e) { Console.Error.WriteLine(e.Message); return 1; }
    }
}
