// Text across the bridge to the core (core/chartcore-ffi, cxx). A rust::Str is a view of UTF-8
// bytes, so the QByteArray it's made from must outlive the call; a rust::String is Rust's own,
// copied out here.
#pragma once

#include <QByteArray>
#include <QString>

#include "rust/cxx.h"

#include <cstddef>

inline rust::Str toRust(const QByteArray &utf8) {
    return rust::Str(utf8.constData(), static_cast<std::size_t>(utf8.size()));
}

inline QByteArray bytesFromRust(const rust::String &s) {
    return QByteArray(s.data(), static_cast<qsizetype>(s.size()));
}

inline QString fromRust(const rust::String &s) {
    return QString::fromUtf8(s.data(), static_cast<qsizetype>(s.size()));
}
