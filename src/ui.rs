use std::{
    borrow::Cow,
    sync::atomic::{AtomicBool, Ordering},
};
static ENGLISH: AtomicBool = AtomicBool::new(true);
pub fn set_english(value: bool) {
    ENGLISH.store(value, Ordering::Relaxed);
}
pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}
pub fn wide(s: &str) -> Vec<u16> {
    super::wide(&tr(s))
}
pub fn tr(s: &str) -> Cow<'_, str> {
    if !english() {
        return Cow::Borrowed(s);
    }
    let translated = match s {
        "Ara" => "Search",
        "Arke ile aç" => "Open with Arke",
        "Ayarlar" => "Settings",
        "Sonuçlar" => "Results",
        "İnternet bağlı" => "Internet connected",
        "İnternet bağlantısı yok" => "No internet connection",
        "Ağ bağlantısı" => "Network connection",
        "Mobil ağ" => "Mobile network",
        "Diğer" => "Other",
        "Sınırlı erişim" => "Limited access",
        "Yalnızca yerel ağ" => "Local network only",
        "Ağ ayarları" => "Network settings",
        "Wi-Fi ayarları" => "Wi-Fi settings",
        "Alt çubuk" => "Taskbar",
        "Genel" => "General",
        "Yazılım güncelleme" => "Software update",
        "Alt+Tab" => "Alt+Tab",
        "Aynı uygulamanın pencerelerini grupla" => "Group windows from the same app",
        "Yalnızca etkin monitör" => "Active monitor only",
        "Yuvarlak köşeler" => "Rounded corners",
        "Sade Alt+Tab teması" => "Minimal Alt+Tab theme",
        "Mac tarzı Dock" => "Mac-style Dock",
        "Windows (mevcut)" => "Windows (current)",
        "Windows Update'i aç" => "Open Windows Update",
        "Windows güncellemelerini denetle ve yükleme seçeneklerini yönet." => {
            "Check for Windows updates and manage installation options."
        }
        "Denetleme ve yükleme Windows Ayarları üzerinden yapılır." => {
            "Checking and installation take place in Windows Settings."
        }
        "Bilgisayarı kapat" => "Shut down",
        "Yeniden başlat" => "Restart",
        "Güç" => "Power",
        "Bilgisayar kapatılsın mı? Açık çalışmalarınızı kaydedin." => {
            "Shut down the PC? Save your open work."
        }
        "Bilgisayar yeniden başlatılsın mı? Açık çalışmalarınızı kaydedin." => {
            "Restart the PC? Save your open work."
        }
        "Başlat" => "Start",
        "Başlangıç" => "Startup",
        "Başlangıç uygulamaları" => "Startup apps",
        "İşlemler" => "Processes",
        "Performans" => "Performance",
        "Ayrıntılar" => "Details",
        "Hizmetler" => "Services",
        "Windows hizmetleri" => "Windows services",
        "Ad" => "Name",
        "Bellek" => "Memory",
        "G/Ç" => "I/O",
        "Ağ" => "Network",
        "İşlemlerde ara…" => "Search processes…",
        "Görev Yöneticisi" => "Task Manager",
        "Görevi sonlandır" => "End task",
        "Uygulama ara" => "Search apps",
        "Uygulama ve dosya ara" => "Search apps and files",
        "Uygulama, dosya ve klasörleri arayın" => "Search apps, files and folders",
        "Tüm uygulamalar için aramaya yaz" => "Type to search all apps",
        "Sabitlenenler" => "Pinned",
        "Pencerelerde ara…" => "Search windows…",
        "Pencere" => "Window",
        "Pencereyi göster" => "Show window",
        "Pencereyi kapat" => "Close window",
        "Simge durumuna küçült" => "Minimize",
        "Seçili pencereyi küçült" => "Minimize selected window",
        "Seçili pencereyi kapat" => "Close selected window",
        "Küçültüldü" => "Minimized",
        "Yanıt yok" => "Not responding",
        "Zorla kapat" => "Force close",
        "Yenile" => "Refresh",
        "Masaüstü ayarları" => "Desktop settings",
        "Tümünü seç" => "Select all",
        "Seçilenlerin yollarını kopyala" => "Copy selected paths",
        "Geri dönüşüm kutusuna taşı" => "Move to Recycle Bin",
        "Geri Dönüşüm Kutusu" => "Recycle Bin",
        "Geri Dönüşüm Kutusunu Boşalt" => "Empty Recycle Bin",
        "Aç" => "Open",
        "Masaüstü" => "Desktop",
        "İndirilenler" => "Downloads",
        "Belgeler" => "Documents",
        "Resimler" => "Pictures",
        "Müzik" => "Music",
        "Videolar" => "Videos",
        "Not Defteri" => "Notepad",
        "Hesap Makinesi" => "Calculator",
        "Ses denetimi" => "Volume control",
        "Ses çıkışı" => "Sound output",
        "Uygulama sesleri" => "App volume",
        "Şu anda ses kullanan uygulama yok" => "No apps are currently playing audio",
        "Şimdi çalıyor" => "Now playing",
        "Medya oturumu yok" => "No media session",
        "Görüntü" => "Screenshot",
        "Video" => "Video",
        "Süre" => "Duration",
        "Geri sayım" => "Countdown",
        "Sınırsız" => "Unlimited",
        "■ Kaydı durdur" => "■ Stop recording",
        "Ekran kaydı sürüyor" => "Screen recording in progress",
        "15 saniye" => "15 seconds",
        "30 saniye" => "30 seconds",
        "60 saniye" => "60 seconds",
        "3 saniye" => "3 seconds",
        "5 saniye" => "5 seconds",
        "10 saniye" => "10 seconds",
        "5 dakika" => "5 minutes",
        "Kapalı" => "Off",
        "Ekran alıntısı kaydedildi" => "Screenshot saved",
        "Video kaydedildi" => "Video saved",
        "Klasörde aç" => "Open in folder",
        "Dosya yolunu kopyala" => "Copy file path",
        "Görüntüyü kopyala" => "Copy image",
        "Farklı kaydet" => "Save as",
        "Bildirimi kapat" => "Dismiss notification",
        "Panoya kopyalandı" => "Copied to clipboard",
        "Ekran alıntısını farklı kaydet" => "Save screenshot as",
        "Ekran kaydı başlatılamadı. FFmpeg kurulumunu ve Video klasörü erişimini kontrol edin." => {
            "Could not start recording. Check FFmpeg and access to the Videos folder."
        }
        "Hava durumu" => "Weather",
        "Güneşli" => "Sunny",
        "Bulutlu" => "Cloudy",
        "Sisli" => "Foggy",
        "Fırtınalı" => "Stormy",
        "Karlı" => "Snowy",
        "Yağmurlu" => "Rainy",
        "Çevrimdışı" => "Offline",
        "Yükleniyor…" => "Loading…",
        "Ocak" => "January",
        "Şubat" => "February",
        "Mart" => "March",
        "Nisan" => "April",
        "Mayıs" => "May",
        "Haziran" => "June",
        "Temmuz" => "July",
        "Ağustos" => "August",
        "Eylül" => "September",
        "Ekim" => "October",
        "Kasım" => "November",
        "Aralık" => "December",
        "Pzt" => "Mon",
        "Sal" => "Tue",
        "Çar" => "Wed",
        "Per" => "Thu",
        "Cum" => "Fri",
        "Cmt" => "Sat",
        "Paz" => "Sun",
        "Bugün" => "Today",
        "Sağ tık · seçenekler" => "Right-click · options",
        "Görev çubuğu ayarları" => "Taskbar settings",
        "Gizle" => "Hide",
        "Simge" => "Icon",
        "Etiket" => "Label",
        "Kutu" => "Box",
        "Küçük simgeler" => "Smaller icons",
        "Dolunca" => "When full",
        "Ses" => "Volume",
        "Gizli simgeler" => "Hidden icons",
        "Konum" => "Position",
        "Alt" => "Bottom",
        "Üst" => "Top",
        "Sol" => "Left",
        "Sağ" => "Right",
        "Orta" => "Center",
        "Simge hizalaması" => "Icon alignment",
        "Görev çubuğu boyutu" => "Taskbar size",
        "Varsayılan" => "Default",
        "Küçük" => "Small",
        "Görev çubuğunu otomatik gizle" => "Automatically hide the taskbar",
        "Düğmeleri birleştir" => "Combine buttons",
        "Düğme etiketlerini göster" => "Show button labels",
        "Asla" => "Never",
        "Her zaman" => "Always",
        _ => {
            let mut out = s.to_string();
            for (a, b) in [
                ("Arka plan işlemleri (", "Background processes ("),
                ("Uygulamalar (", "Apps ("),
                ("Açılma gecikmesi · ", "Opening delay · "),
                ("Başlangıç · ", "Startup · "),
                ("Bugün · ", "Today · "),
                ("Bellek  %", "Memory  %"),
                (" MB/sn", " MB/s"),
                (" işlemi sonlandırılsın mı?", " end this process?"),
                (
                    " zorla sonlandırılsın mı? Kaydedilmemiş veriler kaybolabilir.",
                    " force close? Unsaved data may be lost.",
                ),
                (
                    " açılamadı. Uygulama veya dosya taşınmış olabilir.",
                    " could not be opened. It may have moved.",
                ),
                (" · eski", " · outdated"),
                ("Geri · ", "Countdown · "),
                ("Çekim başlıyor · ", "Capture starts · "),
                (" İptal", " Cancel"),
                (" sn", " sec"),
            ] {
                out = out.replace(a, b);
            }
            for month in [
                "Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül",
                "Ekim", "Kasım", "Aralık",
            ] {
                if let Some(rest) = out.strip_prefix(month) {
                    if rest.starts_with(' ') {
                        out = format!("{}{}", tr(month), rest);
                        break;
                    }
                }
            }
            if let Some(n) = out.strip_suffix(" pencere") {
                if n.parse::<usize>().is_ok() {
                    out = format!("{n} windows");
                }
            }
            if let Some(n) = out.strip_prefix("Süre · ") {
                out = format!("Duration · {n}");
            }
            return if out == s {
                Cow::Borrowed(s)
            } else {
                Cow::Owned(out)
            };
        }
    };
    Cow::Borrowed(translated)
}
