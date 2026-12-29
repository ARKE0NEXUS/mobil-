// Centralized design tokens ("Mobile OS Horizon" — Anatolian Azure & Porcelain Frost)
// and reusable Qt Widgets stylesheets (K6.04 theme foundation).
#pragma once

#include <QColor>
#include <QLayout>
#include <QLayoutItem>
#include <QString>
#include <QWidget>

namespace shell::theme {

// --- Daylight color tokens (crisp light surface + Sapphire Azure accent) ---
inline const QColor BACKGROUND{0xF6, 0xF7, 0xF9};
inline const QColor CANVAS_MIST{0xD8, 0xEB, 0xFD};
inline const QColor CANVAS_WARM{0xEA, 0xF3, 0xFC};
inline const QColor LOCK_TOP{0x88, 0xC2, 0xF7};
inline const QColor LOCK_BOTTOM{0xE5, 0xF0, 0xFC};

inline const QColor SURFACE{0xFF, 0xFF, 0xFF, 240};
inline const QColor SURFACE_ELEVATED{0xFF, 0xFF, 0xFF, 250};
inline const QColor SURFACE_SUBTLE{0xEC, 0xF1, 0xF6, 225};
inline const QColor SURFACE_CRITICAL{0xFE, 0xF0, 0xEE, 248};

inline const QColor TEXT_PRIMARY{0x0F, 0x17, 0x2A};
inline const QColor TEXT_SECONDARY{0x47, 0x55, 0x69};
inline const QColor TEXT_MUTED{0x7C, 0x87, 0x98};
inline const QColor TEXT_ON_ACCENT{0xFF, 0xFF, 0xFF};

inline const QColor ACCENT{0x03, 0x69, 0xA1};  // the same as in the apps (mobil/kit/theme.slint)
inline const QColor ACCENT_ALT{0x0D, 0x94, 0x88};
inline const QColor ACCENT_LIGHT{0xE0, 0xF2, 0xFE};
inline const QColor ACCENT_BORDER{0x03, 0x69, 0xA1, 145};
inline const QColor AMBER{0xF5, 0x9E, 0x0B};

inline const QColor DANGER{0xEF, 0x44, 0x44};
inline const QColor DANGER_BORDER{0xEF, 0x44, 0x44, 190};
inline const QColor DANGER_TEXT{0xDC, 0x26, 0x26};

inline const QColor BORDER_SUBTLE{0x0F, 0x17, 0x2A, 22};
inline const QColor BORDER_LIGHT{0xFF, 0xFF, 0xFF, 242};
inline const QColor SHADOW_SLATE{0x0F, 0x17, 0x2A};

inline const QColor DRAWER_SCRIM{0xF2, 0xF6, 0xFD, 208};
inline const QColor RECENTS_SCRIM{0xEB, 0xF2, 0xFC, 218};
inline const QColor PANEL_SCRIM{0xF5, 0xF8, 0xFC, 238};

// --- Reusable Qt Widgets QSS builders ---

inline QString quick_tile_style(bool active)
{
    if (active) {
        return QStringLiteral(
            "QPushButton { color: #FFFFFF;"
            " background: #0369A1;"
            " border: none; border-radius: 12px;"
            " font-size: 13px; font-weight: 600; padding: 6px 14px; }"
            "QPushButton:pressed { background: #075985; }");
    }
    return QStringLiteral(
        "QPushButton { color: #0F172A; background: #FFFFFF;"
        " border: 1px solid rgba(15,23,42,18); border-radius: 12px;"
        " font-size: 13px; font-weight: 500; padding: 6px 14px; }"
        "QPushButton:pressed { background: #E0F2FE; }"
        "QPushButton:disabled { color: rgba(15,23,42,90); background: rgba(255,255,255,155); }");
}

inline QString slider_style()
{
    return QStringLiteral(
        "QSlider { min-height: 28px; }"
        "QSlider::groove:horizontal { height: 10px; background: rgba(15,23,42,18);"
        " border: none; border-radius: 5px; }"
        "QSlider::sub-page:horizontal {"
        " background: #0369A1; border-radius: 5px; }"
        "QSlider::sub-page:horizontal:disabled { background: transparent; }"
        "QSlider::handle:horizontal { width: 18px; height: 22px; margin: -6px 0; border-radius: 9px;"
        " background: #FFFFFF; border: 2px solid #0369A1; }"
        "QSlider::handle:horizontal:disabled { border-color: #94A3B8; }");
}

inline QString round_close_style(int radius_px = 10)
{
    return QStringLiteral(
               "QPushButton { color: #334155; background: rgba(15,23,42,14);"
               " border: 1px solid rgba(15,23,42,12); border-radius: %1px; font-size: 15px; font-weight: 600; }"
               "QPushButton:pressed { background: rgba(15,23,42,30); color: #0F172A; }")
        .arg(radius_px);
}

inline QString secondary_button_style(int font_px = 14)
{
    return QStringLiteral(
               "QPushButton { color: #0F172A; background: #FFFFFF;"
               " border: 1px solid rgba(15,23,42,20); border-radius: 12px;"
               " padding: 6px 16px; font-size: %1px; font-weight: 500; }"
               "QPushButton:pressed { background: #E0F2FE; }")
        .arg(font_px);
}

inline QString primary_button_style(int font_px = 14)
{
    return QStringLiteral(
               "QPushButton { color: #FFFFFF;"
               " background: #0369A1;"
               " border: none; border-radius: 14px; padding: 8px 20px; font-size: %1px; font-weight: 600; }"
               "QPushButton:pressed { background: #075985; }")
        .arg(font_px);
}

inline QString action_button_style(int font_px = 13)
{
    return QStringLiteral(
               "QPushButton { color: #0369A1; background: rgba(3,105,161,20);"
               " border: none; border-radius: 12px;"
               " padding: 4px 12px; font-size: %1px; font-weight: 600; }"
               "QPushButton:pressed { background: rgba(3,105,161,42); }")
        .arg(font_px);
}

inline QString danger_button_style()
{
    return QStringLiteral(
        "QPushButton { color: #FFFFFF; background: #B91C1C;"
        " border: none; border-radius: 12px; padding: 10px 18px; font-size: 16px; font-weight: 600; }"
        "QPushButton:pressed { background: #991B1B; }");
}

inline QString danger_pill_style()
{
    return QStringLiteral(
        "QPushButton { color: #DC2626; background: rgba(255,255,255,232);"
        " border: 1px solid rgba(239,68,68,80); border-radius: 12px;"
        " padding: 6px 14px; font-size: 13px; font-weight: 600; }"
        "QPushButton:pressed { background: rgba(254,226,226,245); }");
}

inline QString answer_button_style()
{
    return QStringLiteral(
        "QPushButton { color: #FFFFFF; background: #15803D;"
        " border: none; border-radius: 12px; padding: 10px 18px; font-size: 16px; font-weight: 600; }"
        "QPushButton:pressed { background: #166534; }");
}

inline QString call_box_style()
{
    return QStringLiteral(
        "CallPanel { background: rgba(255,255,255,244);"
        " border: 1px solid rgba(15,23,42,26); border-radius: 16px; }");
}

inline QString sim_box_style()
{
    return QStringLiteral(
        "SimPanel { background: rgba(255,255,255,244);"
        " border: 1px solid rgba(15,23,42,26); border-radius: 16px; }");
}

inline QString emergency_box_style()
{
    return QStringLiteral(
        "EmergencyPanel { background: rgba(255,255,255,244);"
        " border: 1.5px solid rgba(239,68,68,140); border-radius: 16px; }");
}

inline QString keypad_orb_style()
{
    return QStringLiteral(
        "QPushButton { color: #0F172A; background: rgba(255,255,255,232);"
        " border: 1px solid rgba(15,23,42,16); border-radius: 14px; font-size: 25px; font-weight: 600; }"
        "QPushButton:pressed { background: #E0F2FE; border-color: #0369A1; }");
}

inline QString password_field_style()
{
    return QStringLiteral(
        "QLineEdit { color: #0F172A; background: rgba(255,255,255,244);"
        " border: 1px solid rgba(15,23,42,26); border-radius: 12px;"
        " padding: 10px 16px; font-size: 18px; }"
        "QLineEdit:focus { border: 2px solid #0369A1; }");
}

inline QString search_field_style()
{
    return QStringLiteral(
        "QLineEdit { color: #0F172A; background: #FFFFFF;"
        " border: 1px solid rgba(15,23,42,20); border-radius: 12px;"
        " padding: 7px 14px; font-size: 14px; }"
        "QLineEdit:focus { border: 1.5px solid #0369A1; background: #FFFFFF; }");
}

inline QString notification_card_style(bool critical)
{
    return critical ? QStringLiteral(
                          "QFrame#notifCard { background: #FFF5F5; border: 1px solid rgba(239,68,68,140);"
                          " border-radius: 18px; }"
                          "QFrame#notifCard QLabel { background: transparent; border: none; }")
                    : QStringLiteral(
                          "QFrame#notifCard { background: #FFFFFF; border: 1px solid rgba(15,23,42,20);"
                          " border-radius: 18px; }"
                          "QFrame#notifCard QLabel { background: transparent; border: none; }");
}

inline void clear_layout(QLayout *layout)
{
    if (!layout)
        return;
    while (QLayoutItem *item = layout->takeAt(0)) {
        if (QLayout *child = item->layout())
            clear_layout(child);
        if (QWidget *w = item->widget()) {
            w->hide();
            w->deleteLater();
        }
        delete item;
    }
}

}  // namespace shell::theme
