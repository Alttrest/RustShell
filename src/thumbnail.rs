use super::*;
pub unsafe fn place(thumb: isize, rect: RECT) -> bool {
    let props = DWM_THUMBNAIL_PROPERTIES {
        dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE,
        rcDestination: rect,
        fVisible: 1,
        ..zeroed()
    };
    DwmUpdateThumbnailProperties(thumb, &props) >= 0
}
pub unsafe fn register(destination: HWND, source: HWND, rect: RECT) -> Option<isize> {
    if IsIconic(source) != 0 {
        return None;
    }
    let mut affinity = 0;
    if GetWindowDisplayAffinity(source, &mut affinity) != 0 && affinity != 0 {
        return None;
    }
    let mut thumb = 0;
    if DwmRegisterThumbnail(destination, source, &mut thumb) < 0 {
        return None;
    }
    let mut size = zeroed::<SIZE>();
    if DwmQueryThumbnailSourceSize(thumb, &mut size) < 0
        || size.cx <= 0
        || size.cy <= 0
        || !place(thumb, rect)
    {
        DwmUnregisterThumbnail(thumb);
        return None;
    }
    Some(thumb)
}
