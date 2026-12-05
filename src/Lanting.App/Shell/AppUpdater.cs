using System.Diagnostics;
using System.Security.Cryptography;
using Lanting.Core.Update;

namespace Lanting.App.Shell;

/// <summary>
/// Mengunduh installer rilis baru dari GitHub lalu menjalankannya tanpa jendela.
/// Installer dijalankan oleh App setelah mutex dilepas, karena Inno menunggu Lanting tertutup (AppMutex).
/// </summary>
public sealed class AppUpdater
{
    // Argumen Inno Setup: tanpa jendela, tanpa pertanyaan, dan jangan ulangi pilihan
    // "Mulai bersama Windows" / ikon desktop (pengguna mungkin sudah mengubahnya di Pengaturan).
    private const string SilentArguments = "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /MERGETASKS=\"!autostart,!desktopicon\"";

    // Installer sekitar 70 MB, jadi waktunya jauh lebih longgar daripada HttpClient lain.
    private static readonly HttpClient Download = new() { Timeout = TimeSpan.FromMinutes(10) };

    private readonly UpdateChecker _checker;

    public AppUpdater(UpdateChecker checker)
    {
        _checker = checker;
    }

    /// <summary>Versi Lanting yang sedang berjalan.</summary>
    public static Version CurrentVersion => typeof(AppUpdater).Assembly.GetName().Version ?? new Version(0, 0, 0);

    /// <summary>
    /// <c>true</c> bila Lanting dipasang lewat installer. Versi portable (zip) tidak punya uninstaller,
    /// jadi tidak bisa diperbarui otomatis.
    /// </summary>
    public static bool IsInstalled => File.Exists(Path.Combine(AppContext.BaseDirectory, "unins000.exe"));

    /// <summary><c>null</c> bila Lanting sudah versi terbaru.</summary>
    public Task<ReleaseInfo?> CheckAsync(CancellationToken cancellationToken) =>
        _checker.FindNewerAsync(CurrentVersion, cancellationToken);

    /// <summary>Mengunduh installer ke folder Temp dan mengembalikan path-nya. Gagal bila sidik jarinya tidak cocok.</summary>
    public async Task<string> DownloadAsync(ReleaseInfo release, CancellationToken cancellationToken)
    {
        if (release.InstallerUrl is null || release.InstallerSha256 is null)
        {
            throw new InvalidOperationException($"Rilis {release.Version} tidak punya installer yang bisa diperiksa.");
        }

        var path = Path.Combine(Path.GetTempPath(), $"Lanting-Setup-{release.Version}.exe");

        using (var response = await Download.GetAsync(release.InstallerUrl, HttpCompletionOption.ResponseHeadersRead, cancellationToken).ConfigureAwait(false))
        {
            response.EnsureSuccessStatusCode();
            await using var file = File.Create(path);
            await response.Content.CopyToAsync(file, cancellationToken).ConfigureAwait(false);
        }

        await using (var file = File.OpenRead(path))
        {
            var hash = Convert.ToHexString(await SHA256.HashDataAsync(file, cancellationToken).ConfigureAwait(false));
            if (string.Equals(hash, release.InstallerSha256, StringComparison.OrdinalIgnoreCase))
            {
                return path;
            }
        }

        File.Delete(path);
        throw new InvalidDataException($"Sidik jari installer {release.Version} tidak cocok; unduhan dibuang.");
    }

    /// <summary>Menjalankan installer tanpa jendela. Panggil setelah mutex Lanting dilepas.</summary>
    public static void LaunchInstaller(string installerPath)
    {
        StartupLog.Write($"Menjalankan installer: {installerPath}");
        Process.Start(new ProcessStartInfo(installerPath, SilentArguments) { UseShellExecute = true });
    }
}
