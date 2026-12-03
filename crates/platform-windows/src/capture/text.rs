//! Rasterize a small Unicode signature once, then composite it on the capture GPU.
use fastrecorder_core::TextOverlay;
use windows::{
    Win32::{
        Foundation::{COLORREF, RECT},
        Graphics::{Direct3D::*, Direct3D11::*, Dxgi::Common::*, Gdi::*},
    },
    core::{Error, Result, w},
};

struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    font: HFONT,
    old_bitmap: HGDIOBJ,
    old_font: HGDIOBJ,
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old_font);
            SelectObject(self.dc, self.old_bitmap);
            let _ = DeleteObject(self.font.into());
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

fn rasterize(config: &TextOverlay, width: u32, height: u32) -> Result<(Vec<u8>, u32, u32)> {
    let margin = config.margin(width, height);
    let max_width = width.saturating_sub(2 * margin).clamp(1, 4096);
    let font_height = ((config.size as f64 * height as f64 / 1080.).round() as i32).clamp(8, 144);
    let pad = (font_height / 3).max(3) as u32;
    let bitmap_height = ((font_height as u32 + 6) * 4 + 2 * pad)
        .min(height.saturating_sub(2 * margin))
        .max(1);
    unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return Err(Error::from_thread());
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: max_width as i32,
                biHeight: -(bitmap_height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(bitmap) => bitmap,
            Err(error) => {
                let _ = DeleteDC(dc);
                return Err(error);
            }
        };
        let font = CreateFontW(
            -font_height,
            0,
            0,
            0,
            FW_SEMIBOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            DEFAULT_PITCH.0 as u32,
            w!("Segoe UI"),
        );
        if font.is_invalid() {
            let error = Error::from_thread();
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(dc);
            return Err(error);
        }
        let _canvas = Canvas {
            dc,
            bitmap,
            font,
            old_bitmap: SelectObject(dc, bitmap.into()),
            old_font: SelectObject(dc, font.into()),
        };
        let bytes = std::slice::from_raw_parts_mut(
            bits.cast::<u8>(),
            (max_width * bitmap_height * 4) as usize,
        );
        bytes.fill(0);
        SetTextColor(dc, COLORREF(0x00ffffff));
        SetBkColor(dc, COLORREF(0));
        SetBkMode(dc, TRANSPARENT);
        let mut text: Vec<u16> = config
            .text
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .encode_utf16()
            .collect();
        let mut rect = RECT {
            left: pad as i32,
            top: pad as i32,
            right: (max_width.saturating_sub(pad)).max(pad + 1) as i32,
            bottom: 0,
        };
        let flags = DT_WORDBREAK | DT_NOPREFIX;
        if DrawTextW(dc, &mut text, &mut rect, flags | DT_CALCRECT) == 0 {
            return Err(Error::from_thread());
        }
        // The texture and preview share exactly the same wrap and truncation.
        let text_width = (rect.right.max(0) as u32 + pad).min(max_width);
        let text_height = (rect.bottom.max(0) as u32 + pad).min(bitmap_height);
        rect.right = text_width.saturating_sub(pad) as i32;
        rect.bottom = text_height.saturating_sub(pad) as i32;
        DrawTextW(dc, &mut text, &mut rect, flags | DT_END_ELLIPSIS);
        let _ = GdiFlush();
        let mut rgba = vec![0u8; (text_width * text_height * 4) as usize];
        let rgb = config.rgb();
        let contrast = if config.color == 1 {
            [255., 255., 255.]
        } else {
            [0., 0., 0.]
        };
        for y in 0..text_height {
            for x in 0..text_width {
                let coverage = bytes[((y * max_width + x) * 4) as usize] as f32 / 255.;
                let mut shadow = 0f32;
                for dy in 0..=2 {
                    for dx in 0..=2 {
                        if x >= dx && y >= dy {
                            shadow = shadow.max(
                                bytes[(((y - dy) * max_width + x - dx) * 4) as usize] as f32 / 255.
                                    * 0.7,
                            );
                        }
                    }
                }
                let back = if config.background { 0.65 } else { 0. };
                let alpha = coverage + (shadow + back * (1. - shadow)) * (1. - coverage);
                let at = ((y * text_width + x) * 4) as usize;
                for c in 0..3 {
                    let under = contrast[c] * (shadow + back * (1. - shadow));
                    rgba[at + c] =
                        (rgb[c] as f32 * coverage + under * (1. - coverage)).round() as u8;
                }
                rgba[at + 3] = (alpha * 255.).round() as u8;
            }
        }
        Ok((rgba, text_width, text_height))
    }
}

pub(crate) struct Signature {
    view: ID3D11ShaderResourceView,
    vertex: ID3D11VertexShader,
    pixel: ID3D11PixelShader,
    blend: ID3D11BlendState,
    constants: ID3D11Buffer,
    origin: (u32, u32),
    size: (u32, u32),
}
impl Signature {
    pub fn new(
        device: &ID3D11Device,
        config: &TextOverlay,
        width: u32,
        height: u32,
    ) -> Result<Self> {
        let (bytes, tw, th) = rasterize(config, width, height)?;
        let origin = config.origin(width, height, tw, th);
        unsafe {
            let mut texture = None;
            device.CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Width: tw,
                    Height: th,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_IMMUTABLE,
                    BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                    ..Default::default()
                },
                Some(&D3D11_SUBRESOURCE_DATA {
                    pSysMem: bytes.as_ptr().cast(),
                    SysMemPitch: tw * 4,
                    SysMemSlicePitch: 0,
                }),
                Some(&mut texture),
            )?;
            let (mut view, mut vertex, mut pixel, mut blend, mut constants) =
                (None, None, None, None, None);
            device.CreateShaderResourceView(texture.as_ref().unwrap(), None, Some(&mut view))?;
            device.CreateVertexShader(
                include_bytes!(concat!(env!("OUT_DIR"), "/color-vertex.cso")),
                None,
                Some(&mut vertex),
            )?;
            device.CreatePixelShader(
                include_bytes!(concat!(env!("OUT_DIR"), "/text-pixel.cso")),
                None,
                Some(&mut pixel),
            )?;
            let mut desc = D3D11_BLEND_DESC::default();
            desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            device.CreateBlendState(&desc, Some(&mut blend))?;
            let placement = [origin.0 as f32, origin.1 as f32, 0., 0.];
            device.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: 16,
                    Usage: D3D11_USAGE_IMMUTABLE,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                    ..Default::default()
                },
                Some(&D3D11_SUBRESOURCE_DATA {
                    pSysMem: placement.as_ptr().cast(),
                    ..Default::default()
                }),
                Some(&mut constants),
            )?;
            Ok(Self {
                view: view.unwrap(),
                vertex: vertex.unwrap(),
                pixel: pixel.unwrap(),
                blend: blend.unwrap(),
                constants: constants.unwrap(),
                origin,
                size: (tw, th),
            })
        }
    }
    pub fn draw(
        &self,
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        output: &ID3D11Texture2D,
    ) -> Result<()> {
        unsafe {
            let mut target = None;
            device.CreateRenderTargetView(output, None, Some(&mut target))?;
            context.IASetInputLayout(None);
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.VSSetShader(&self.vertex, None);
            context.PSSetShader(&self.pixel, None);
            context.PSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            context.PSSetShaderResources(0, Some(&[Some(self.view.clone())]));
            context.OMSetRenderTargets(Some(&[target]), None);
            context.OMSetBlendState(&self.blend, None, u32::MAX);
            context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: self.origin.0 as f32,
                TopLeftY: self.origin.1 as f32,
                Width: self.size.0 as f32,
                Height: self.size.1 as f32,
                MaxDepth: 1.,
                ..Default::default()
            }]));
            context.Draw(3, 0);
            context.PSSetShaderResources(0, Some(&[None]));
            context.OMSetRenderTargets(None, None);
            context.OMSetBlendState(None, None, u32::MAX);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unicode_mask_is_bounded_and_premultiplied() {
        for (width, height) in [(1920, 1080), (640, 360), (32, 32)] {
            for color in 0..3 {
                let config = TextOverlay {
                    enabled: true,
                    text: "Автор & команда\nexample.org/контакты".into(),
                    color,
                    ..Default::default()
                };
                let (rgba, tw, th) = rasterize(&config, width, height).unwrap();
                assert!(tw > 0 && tw <= width && th > 0 && th <= height);
                assert_eq!(rgba.len(), (tw * th * 4) as usize);
                assert!(
                    rgba.chunks_exact(4)
                        .all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3])
                );
                assert!(rgba.chunks_exact(4).any(|p| p[3] > 0));
            }
        }
    }

    #[test]
    fn long_url_stays_inside_the_texture_without_background() {
        let config = TextOverlay {
            enabled: true,
            text: format!("https://example.org/{}", "я".repeat(200)),
            background: false,
            ..Default::default()
        };
        let (rgba, width, height) = rasterize(&config, 320, 240).unwrap();
        assert!(width <= 320 && height <= 240);
        assert!(rgba.chunks_exact(4).any(|p| p[3] == 0));
    }

    #[test]
    fn warp_composites_only_inside_the_selected_corner() {
        // Headless WARP renders a synthetic frame; no desktop or microphone capture.
        unsafe {
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                windows::Win32::Foundation::HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .unwrap();
            let device = device.unwrap();
            let context = context.unwrap();
            for position in 0..4 {
                let config = TextOverlay {
                    enabled: true,
                    text: "Автор · example.org".into(),
                    position,
                    ..Default::default()
                };
                let signature = Signature::new(&device, &config, 640, 360).unwrap();
                let mut desc = D3D11_TEXTURE2D_DESC {
                    Width: 640,
                    Height: 360,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                    ..Default::default()
                };
                let mut output = None;
                device
                    .CreateTexture2D(&desc, None, Some(&mut output))
                    .unwrap();
                let output = output.unwrap();
                let mut view = None;
                device
                    .CreateRenderTargetView(&output, None, Some(&mut view))
                    .unwrap();
                context.ClearRenderTargetView(view.as_ref().unwrap(), &[0., 0., 0., 1.]);
                signature.draw(&device, &context, &output).unwrap();
                desc.Usage = D3D11_USAGE_STAGING;
                desc.BindFlags = 0;
                desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                let mut readback = None;
                device
                    .CreateTexture2D(&desc, None, Some(&mut readback))
                    .unwrap();
                let readback = readback.unwrap();
                context.CopyResource(&readback, &output);
                let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                context
                    .Map(&readback, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                    .unwrap();
                let pixels = std::slice::from_raw_parts(
                    mapped.pData.cast::<u8>(),
                    (mapped.RowPitch * 360) as usize,
                )
                .to_vec();
                context.Unmap(&readback, 0);
                let mut changed = 0;
                for y in 0..360 {
                    for x in 0..640 {
                        let at = (y * mapped.RowPitch + x * 4) as usize;
                        if pixels[at..at + 3] != [0, 0, 0] {
                            changed += 1;
                            assert!(
                                x >= signature.origin.0
                                    && x < signature.origin.0 + signature.size.0
                            );
                            assert!(
                                y >= signature.origin.1
                                    && y < signature.origin.1 + signature.size.1
                            );
                        }
                    }
                }
                assert!(
                    changed > 10,
                    "The signature must actually reach the output texture"
                );
            }
        }
    }
}
