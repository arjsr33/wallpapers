// Baseline JPEGs can be downsampled in the inverse DCT before allocating
// RGB pixels. Avoid full-sized 4K/8K buffers for ordinary camera photos.
pub(crate) fn scaled_jpeg(
    reader: impl std::io::Read,
    width: u32,
    height: u32,
    fill: bool,
) -> anyhow::Result<(image::DynamicImage, (u32, u32))> {
    use jpeg_decoder::{CodingProcess, Decoder, PixelFormat};
    let mut decoder = Decoder::new(reader);
    decoder.read_info()?;
    let info = decoder
        .info()
        .ok_or_else(|| anyhow::anyhow!("Missing JPEG dimensions"))?;
    let dims = (u32::from(info.width), u32::from(info.height));
    anyhow::ensure!(
        info.coding_process == CodingProcess::DctSequential
            && info.pixel_format == PixelFormat::RGB24
            && u64::from(dims.0) * u64::from(dims.1) <= 64_000_000,
        "Use the standard decoder"
    );
    // The decoder accepts a reduction when EITHER axis meets the request.
    // A span crops, so require BOTH axes before allowing that reduction.
    let target = if fill {
        let factor = [8, 4, 2]
            .into_iter()
            .find(|&n| dims.0.div_ceil(n) >= width && dims.1.div_ceil(n) >= height)
            .unwrap_or(1);
        (dims.0.div_ceil(factor), dims.1.div_ceil(factor))
    } else {
        (width, height)
    };
    let (w, h) = decoder.scale(target.0.try_into()?, target.1.try_into()?)?;
    decoder.set_max_decoding_buffer_size(if fill {
        64_000_000 * 3
    } else {
        8 * 1024 * 1024
    });
    let rgb = image::RgbImage::from_raw(w.into(), h.into(), decoder.decode()?)
        .ok_or_else(|| anyhow::anyhow!("Invalid JPEG data"))?;
    Ok((rgb.into(), dims))
}

pub(crate) fn jpeg_file(
    path: &std::path::Path,
    width: u32,
    height: u32,
    fill: bool,
) -> anyhow::Result<(image::DynamicImage, (u32, u32))> {
    scaled_jpeg(
        std::io::BufReader::new(std::fs::File::open(path)?),
        width,
        height,
        fill,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_can_reduce_more_than_fill() {
        for (w, h) in [(1600, 400), (400, 1600)] {
            let mut bytes = Vec::new();
            image::codecs::jpeg::JpegEncoder::new(&mut bytes)
                .encode_image(&image::RgbImage::new(w, h))
                .unwrap();
            let (fit, original) = scaled_jpeg(&bytes[..], 180, 180, false).unwrap();
            let (fill, _) = scaled_jpeg(&bytes[..], 180, 180, true).unwrap();
            assert_eq!(original, (w, h));
            assert_eq!((fit.width(), fit.height()), (w / 8, h / 8));
            assert_eq!((fill.width(), fill.height()), (w / 2, h / 2));
            assert_eq!(
                crate::bing::decode_scaled(&bytes, 180, 180)
                    .unwrap()
                    .dimensions(),
                if w < h { (45, 180) } else { (180, 45) }
            );
        }
    }
}
