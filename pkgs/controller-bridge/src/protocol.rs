use std::io::{Read, Write};

use anyhow::{bail, ensure, Context, Result};

/// Maximum allowed wire frame payload size (64 KiB).
pub const MAX_FRAME_LEN: usize = 64 * 1024;

const TAG_HANDSHAKE: u8 = 1;
const TAG_INPUT_REPORT: u8 = 2;
const TAG_OUTPUT_REPORT: u8 = 3;
const TAG_GET_REPORT_REQ: u8 = 4;
const TAG_GET_REPORT_REPLY: u8 = 5;
const TAG_SET_REPORT_REQ: u8 = 6;
const TAG_SET_REPORT_REPLY: u8 = 7;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Packet {
    Handshake {
        descriptor: Vec<u8>,
        bus: u16,
        vid: u32,
        pid: u32,
        name: String,
    },
    InputReport(Vec<u8>),
    OutputReport(Vec<u8>),
    GetReportReq {
        id: u32,
        rnum: u8,
        rtype: u8,
    },
    GetReportReply {
        id: u32,
        err: u32,
        data: Vec<u8>,
    },
    SetReportReq {
        id: u32,
        rnum: u8,
        rtype: u8,
        data: Vec<u8>,
    },
    SetReportReply {
        id: u32,
        err: u32,
    },
}

impl Packet {
    /// Encode this packet into a length-prefixed frame `[u32 BE len][u8 tag][payload]`
    /// and write it in a single `write_all` call for minimal TCP_NODELAY latency.
    pub fn write_to<W: Write>(&self, writer: &mut W) -> Result<()> {
        let mut frame = Vec::with_capacity(self.encoded_payload_len() + 4);
        frame.extend_from_slice(&[0u8; 4]); // placeholder for length

        match self {
            Packet::Handshake {
                descriptor,
                bus,
                vid,
                pid,
                name,
            } => {
                let name_bytes = name.as_bytes();
                let name_len = u16::try_from(name_bytes.len())
                    .context("device name exceeds u16 length")?;
                let desc_len = u32::try_from(descriptor.len())
                    .context("report descriptor exceeds u32 length")?;

                frame.push(TAG_HANDSHAKE);
                frame.extend_from_slice(&bus.to_be_bytes());
                frame.extend_from_slice(&vid.to_be_bytes());
                frame.extend_from_slice(&pid.to_be_bytes());
                frame.extend_from_slice(&name_len.to_be_bytes());
                frame.extend_from_slice(name_bytes);
                frame.extend_from_slice(&desc_len.to_be_bytes());
                frame.extend_from_slice(descriptor);
            }
            Packet::InputReport(data) => {
                frame.push(TAG_INPUT_REPORT);
                frame.extend_from_slice(data);
            }
            Packet::OutputReport(data) => {
                frame.push(TAG_OUTPUT_REPORT);
                frame.extend_from_slice(data);
            }
            Packet::GetReportReq { id, rnum, rtype } => {
                frame.push(TAG_GET_REPORT_REQ);
                frame.extend_from_slice(&id.to_be_bytes());
                frame.push(*rnum);
                frame.push(*rtype);
            }
            Packet::GetReportReply { id, err, data } => {
                frame.push(TAG_GET_REPORT_REPLY);
                frame.extend_from_slice(&id.to_be_bytes());
                frame.extend_from_slice(&err.to_be_bytes());
                frame.extend_from_slice(data);
            }
            Packet::SetReportReq {
                id,
                rnum,
                rtype,
                data,
            } => {
                frame.push(TAG_SET_REPORT_REQ);
                frame.extend_from_slice(&id.to_be_bytes());
                frame.push(*rnum);
                frame.push(*rtype);
                frame.extend_from_slice(data);
            }
            Packet::SetReportReply { id, err } => {
                frame.push(TAG_SET_REPORT_REPLY);
                frame.extend_from_slice(&id.to_be_bytes());
                frame.extend_from_slice(&err.to_be_bytes());
            }
        }

        let payload_len = frame.len() - 4;
        ensure!(
            payload_len <= MAX_FRAME_LEN,
            "encoded frame size {payload_len} exceeds MAX_FRAME_LEN ({MAX_FRAME_LEN})"
        );
        let len_bytes = (payload_len as u32).to_be_bytes();
        frame[..4].copy_from_slice(&len_bytes);

        writer.write_all(&frame).context("failed to write packet")?;
        Ok(())
    }

    /// Read a length-prefixed packet from `reader`.
    pub fn read_from<R: Read>(reader: &mut R) -> Result<Self> {
        let mut len_buf = [0u8; 4];
        reader
            .read_exact(&mut len_buf)
            .context("failed to read frame length")?;
        let payload_len = u32::from_be_bytes(len_buf) as usize;

        ensure!(payload_len >= 1, "received empty frame");
        ensure!(
            payload_len <= MAX_FRAME_LEN,
            "frame size {payload_len} exceeds MAX_FRAME_LEN ({MAX_FRAME_LEN})"
        );

        let mut payload = vec![0u8; payload_len];
        reader
            .read_exact(&mut payload)
            .context("failed to read frame payload")?;

        let tag = payload[0];
        let body = &payload[1..];

        match tag {
            TAG_HANDSHAKE => {
                let mut cur = Cursor::new(body);
                let bus = cur.read_u16()?;
                let vid = cur.read_u32()?;
                let pid = cur.read_u32()?;
                let name_len = cur.read_u16()? as usize;
                let name_bytes = cur.read_slice(name_len)?;
                let name = String::from_utf8(name_bytes.to_vec())
                    .context("invalid UTF-8 in handshake device name")?;
                let desc_len = cur.read_u32()? as usize;
                let descriptor = cur.read_slice(desc_len)?.to_vec();
                ensure!(cur.remaining() == 0, "trailing bytes in Handshake packet");
                Ok(Packet::Handshake {
                    descriptor,
                    bus,
                    vid,
                    pid,
                    name,
                })
            }
            TAG_INPUT_REPORT => Ok(Packet::InputReport(body.to_vec())),
            TAG_OUTPUT_REPORT => Ok(Packet::OutputReport(body.to_vec())),
            TAG_GET_REPORT_REQ => {
                let mut cur = Cursor::new(body);
                let id = cur.read_u32()?;
                let rnum = cur.read_u8()?;
                let rtype = cur.read_u8()?;
                ensure!(cur.remaining() == 0, "trailing bytes in GetReportReq");
                Ok(Packet::GetReportReq { id, rnum, rtype })
            }
            TAG_GET_REPORT_REPLY => {
                let mut cur = Cursor::new(body);
                let id = cur.read_u32()?;
                let err = cur.read_u32()?;
                let data = cur.rest().to_vec();
                Ok(Packet::GetReportReply { id, err, data })
            }
            TAG_SET_REPORT_REQ => {
                let mut cur = Cursor::new(body);
                let id = cur.read_u32()?;
                let rnum = cur.read_u8()?;
                let rtype = cur.read_u8()?;
                let data = cur.rest().to_vec();
                Ok(Packet::SetReportReq {
                    id,
                    rnum,
                    rtype,
                    data,
                })
            }
            TAG_SET_REPORT_REPLY => {
                let mut cur = Cursor::new(body);
                let id = cur.read_u32()?;
                let err = cur.read_u32()?;
                ensure!(cur.remaining() == 0, "trailing bytes in SetReportReply");
                Ok(Packet::SetReportReply { id, err })
            }
            other => bail!("unknown packet tag: {other}"),
        }
    }

    fn encoded_payload_len(&self) -> usize {
        match self {
            Packet::Handshake {
                descriptor, name, ..
            } => 1 + 2 + 4 + 4 + 2 + name.len() + 4 + descriptor.len(),
            Packet::InputReport(data) | Packet::OutputReport(data) => 1 + data.len(),
            Packet::GetReportReq { .. } => 1 + 4 + 1 + 1,
            Packet::GetReportReply { data, .. } => 1 + 4 + 4 + data.len(),
            Packet::SetReportReq { data, .. } => 1 + 4 + 1 + 1 + data.len(),
            Packet::SetReportReply { .. } => 1 + 4 + 4,
        }
    }
}

struct Cursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    fn read_slice(&mut self, n: usize) -> Result<&'a [u8]> {
        ensure!(
            self.remaining() >= n,
            "unexpected end of packet (needed {n} bytes, have {})",
            self.remaining()
        );
        let slice = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(slice)
    }

    fn read_u8(&mut self) -> Result<u8> {
        Ok(self.read_slice(1)?[0])
    }

    fn read_u16(&mut self) -> Result<u16> {
        let bytes: [u8; 2] = self.read_slice(2)?.try_into().unwrap();
        Ok(u16::from_be_bytes(bytes))
    }

    fn read_u32(&mut self) -> Result<u32> {
        let bytes: [u8; 4] = self.read_slice(4)?.try_into().unwrap();
        Ok(u32::from_be_bytes(bytes))
    }

    fn rest(&mut self) -> &'a [u8] {
        let slice = &self.buf[self.pos..];
        self.pos = self.buf.len();
        slice
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_all_packets() {
        let packets = vec![
            Packet::Handshake {
                descriptor: vec![0x05, 0x01, 0x09, 0x05, 0xa1, 0x01],
                bus: 0x05,
                vid: 0x28de,
                pid: 0x1106,
                name: "Steam Controller".to_string(),
            },
            Packet::InputReport(vec![0x03, 0x01, 0x02, 0xff]),
            Packet::OutputReport(vec![0x8f, 0x07, 0x00]),
            Packet::GetReportReq {
                id: 42,
                rnum: 3,
                rtype: 0,
            },
            Packet::GetReportReply {
                id: 42,
                err: 0,
                data: vec![0x03, 0xaa, 0xbb],
            },
            Packet::SetReportReq {
                id: 99,
                rnum: 3,
                rtype: 0,
                data: vec![0x03, 0xde, 0xad, 0xbe, 0xef],
            },
            Packet::SetReportReply { id: 99, err: 5 },
        ];

        let mut wire = Vec::new();
        for pkt in &packets {
            pkt.write_to(&mut wire).unwrap();
        }

        let mut reader = wire.as_slice();
        for expected in &packets {
            let decoded = Packet::read_from(&mut reader).unwrap();
            assert_eq!(&decoded, expected);
        }
        assert!(reader.is_empty());
    }

    #[test]
    fn rejects_oversized_frame() {
        let fake_len = ((MAX_FRAME_LEN + 1) as u32).to_be_bytes();
        let mut reader = fake_len.as_slice();
        assert!(Packet::read_from(&mut reader).is_err());
    }
}
