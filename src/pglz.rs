/// PostgreSQL pglz decompressor.
///
/// The pglz format uses control bytes where each bit (LSB first) indicates
/// whether the next item is a literal byte (0) or a back-reference (1).
/// A back-reference is 2 bytes:
///   byte[0] low nibble  = match length - 3  (length = 3..18)
///   byte[0] high nibble + byte[1] = 12-bit backward offset (1..4095)

pub fn decompress(input: &[u8], rawsize: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(rawsize);
    let mut i = 0;

    while i < input.len() && out.len() < rawsize {
        let mut ctrl = input[i] as u32;
        i += 1;

        for _ in 0..8 {
            if i >= input.len() || out.len() >= rawsize {
                break;
            }

            if ctrl & 1 != 0 {
                // Back-reference: 2 bytes encode length and backward offset.
                // If length nibble == 0x0f (encoding 18), a 3rd byte extends
                // the length by 0-255, enabling match lengths up to 273.
                if i + 1 >= input.len() {
                    return None;
                }
                let b0 = input[i] as usize;
                let b1 = input[i + 1] as usize;
                i += 2;

                let mut len = (b0 & 0x0f) + 3;
                let off = ((b0 & 0xf0) << 4) | b1;

                if len == 18 {
                    if i >= input.len() {
                        return None;
                    }
                    len += input[i] as usize;
                    i += 1;
                }

                if off == 0 || off > out.len() {
                    return None;
                }

                // Copy len bytes from out[current_pos - off].
                // For overlapping copies (len > off), read out.len()-off each time
                // since both source and destination advance at the same rate.
                for _ in 0..len {
                    if out.len() >= rawsize {
                        break;
                    }
                    let src = out.len() - off;
                    let byte = out[src];
                    out.push(byte);
                }
            } else {
                // Literal byte
                out.push(input[i]);
                i += 1;
            }

            ctrl >>= 1;
        }
    }

    Some(out)
}
