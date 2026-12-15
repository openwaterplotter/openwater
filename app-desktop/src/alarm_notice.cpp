// Windows notifications through the Windows SDK's own API (C++/WinRT, part of the SDK: no new
// dependency). The Store build has the package's identity, which notifications need; a plain
// build (development) gets one through a key under HKCU\Software\Classes\AppUserModelId.
#include "alarm_notice.h"

#ifdef Q_OS_WIN

#include <QCoreApplication>
#include <QMetaObject>
#include <QPointer>

#include <windows.h>
#include <appmodel.h>
#include <shobjidl_core.h>

#include <winrt/Windows.Data.Xml.Dom.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.UI.Notifications.h>

namespace wn = winrt::Windows::UI::Notifications;
namespace xml = winrt::Windows::Data::Xml::Dom;

namespace {

// The plain build's identity: not the Store's, so the two never mix.
constexpr wchar_t kDevId[] = L"OpenWater.Chartplotter.Dev";

bool packaged() {
    UINT32 length = 0;
    return GetCurrentPackageFullName(&length, nullptr) != APPMODEL_ERROR_NO_PACKAGE;
}

// The plain build: name the process, and tell Windows the name to show on its notifications.
void registerDevId() {
    SetCurrentProcessExplicitAppUserModelID(kDevId);
    const std::wstring key = std::wstring(L"Software\\Classes\\AppUserModelId\\") + kDevId;
    HKEY h = nullptr;
    if (RegCreateKeyExW(HKEY_CURRENT_USER, key.c_str(), 0, nullptr, 0, KEY_SET_VALUE, nullptr, &h, nullptr) != ERROR_SUCCESS)
        return;
    const wchar_t name[] = L"OpenWater Chartplotter";
    RegSetValueExW(h, L"DisplayName", 0, REG_SZ, reinterpret_cast<const BYTE *>(name), sizeof(name));
    RegCloseKey(h);
}

QString escaped(const QString &text) { return text.toHtmlEscaped(); }

}  // namespace

// One notification at a time, under this name, so a new one replaces it and it can be taken
// out of the list in Windows' notification center.
constexpr wchar_t kTag[] = L"alarm";
constexpr wchar_t kGroup[] = L"alarms";

struct AlarmNotice::Impl {
    bool packaged = false;
    wn::ToastNotifier notifier{nullptr};
    wn::ToastNotification toast{nullptr};
    winrt::event_token activated{};
};

AlarmNotice::AlarmNotice(QObject *parent) : QObject(parent), m(std::make_unique<Impl>()) {
    m->packaged = packaged();
    try {
        if (m->packaged) {
            m->notifier = wn::ToastNotificationManager::CreateToastNotifier();
        } else {
            registerDevId();
            m->notifier = wn::ToastNotificationManager::CreateToastNotifier(kDevId);
        }
    } catch (const winrt::hresult_error &e) {
        qWarning("alarm notice: no notifications (%s)", qPrintable(QString::fromStdWString(std::wstring(e.message()))));
    }
    // One left from a copy that didn't close properly.
    removeFromList();
}

// Out of the notification center's list too (hiding only takes it off the screen).
void AlarmNotice::removeFromList() {
    if (!m->notifier) return;
    try {
        if (m->packaged) wn::ToastNotificationManager::History().Remove(kTag, kGroup);
        else wn::ToastNotificationManager::History().Remove(kTag, kGroup, kDevId);
    } catch (const winrt::hresult_error &) {
    }
}

AlarmNotice::~AlarmNotice() { show(QString()); }

void AlarmNotice::show(const QString &text) {
    if (text == m_text || !m->notifier) return;
    m_text = text;
    try {
        if (m->toast) {
            m->toast.Activated(m->activated);
            m->notifier.Hide(m->toast);
            m->toast = nullptr;
        }
        removeFromList();
        if (text.isEmpty()) return;
        // "alarm": stays on screen until answered. Silent: the app sounds the alarm itself.
        const QString doc = QStringLiteral(
            "<toast scenario=\"alarm\" launch=\"show\">"
            "<visual><binding template=\"ToastGeneric\"><text>%1</text></binding></visual>"
            "<audio silent=\"true\"/>"
            "<actions>"
            "<action content=\"Silence\" arguments=\"silence\" activationType=\"foreground\"/>"
            "<action content=\"Show\" arguments=\"show\" activationType=\"foreground\"/>"
            "</actions></toast>").arg(escaped(text));
        xml::XmlDocument x;
        x.LoadXml(winrt::hstring(reinterpret_cast<const wchar_t *>(doc.utf16())));
        m->toast = wn::ToastNotification(x);
        m->toast.Tag(kTag);
        m->toast.Group(kGroup);
        // Answered on a Windows thread: posted to qApp (which outlives this object), and `self`
        // read only on the GUI thread, where this object is destroyed.
        QPointer<AlarmNotice> self(this);
        m->activated = m->toast.Activated([self](const wn::ToastNotification &, const winrt::Windows::Foundation::IInspectable &args) {
            const auto a = args.try_as<wn::ToastActivatedEventArgs>();
            const bool silence = a && a.Arguments() == L"silence";
            QMetaObject::invokeMethod(qApp, [self, silence] {
                if (!self) return;
                if (silence) emit self->silenceRequested();
                else emit self->showRequested();
            }, Qt::QueuedConnection);
        });
        m->notifier.Show(m->toast);
    } catch (const winrt::hresult_error &e) {
        qWarning("alarm notice: %s", qPrintable(QString::fromStdWString(std::wstring(e.message()))));
    }
}

#else

struct AlarmNotice::Impl {};
AlarmNotice::AlarmNotice(QObject *parent) : QObject(parent) {}
AlarmNotice::~AlarmNotice() = default;
void AlarmNotice::show(const QString &text) { m_text = text; }
void AlarmNotice::removeFromList() {}

#endif
