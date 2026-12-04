namespace Lanting.Core.Localization;

/// <summary>Bahasa tampilan Lanting. Disimpan sebagai angka di settings.json, jadi urutannya jangan diubah.</summary>
public enum AppLanguage
{
    Indonesian,
    English,
}

/// <summary>Memilih teks sesuai bahasa yang sedang dipakai. <see cref="T"/> bisa dipanggil langsung di semua file (global using di csproj).</summary>
public static class Lang
{
    /// <summary>
    /// Diisi sekali saat aplikasi mulai, sebelum ada tampilan yang dibuat. Sebagian besar teks hanya dipasang
    /// sekali, jadi bahasa baru berlaku setelah Lanting dimulai ulang.
    /// </summary>
    public static AppLanguage Current { get; set; } = AppLanguage.Indonesian;

    /// <summary>Contoh: <c>T("Pengaturan", "Settings")</c>.</summary>
    public static string T(string indonesian, string english) =>
        Current == AppLanguage.English ? english : indonesian;
}
