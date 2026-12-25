"""Geometry of the new stream screen, in pixels."""

BOX_H = 176
TRAY_H = 180
LIFT = 0.1  # share of the tray's height the box moves up when it opens


def box_top(window_h, picker_open):
    top = (window_h - BOX_H) / 2
    return top - TRAY_H * LIFT if picker_open else top


def tray_rect(window_h):
    """Top and height of the open tray, right under the box."""
    return box_top(window_h, True) + BOX_H, TRAY_H
