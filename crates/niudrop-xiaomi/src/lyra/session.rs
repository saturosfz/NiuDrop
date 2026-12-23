// SPDX-License-Identifier: GPL-2.0-only
// Derived from NekoDrop (https://github.com/zheznanohana/nekodrop), GPL-2.0-only; adapted for NiuDrop.
use super::*;
const NET: &str = "00150323";
const SHARE: &str = "com.miui.mishare.connectivity:miLyraShareTransfer";

#[derive(Default)]
struct Channel {
    local: u32,
    remote: u32,
    peer: u32,
    full: u32,
    key: Option<[u8; 32]>,
    early_port: Option<Vec<u8>>,
}
impl Channel {
    fn decode_raw(&self, f: &LogicalFrameMsg) -> Result<LogicalInner> {
        ensure(
            f.encrypted() == self.key.is_some(),
            "unexpected Lyra encryption state",
        )?;
        let raw = match &self.key {
            Some(k) => open(k, f.body())?,
            None => f.body().to_vec(),
        };
        Ok(LogicalInner::decode(&raw[..])?)
    }
    fn decode(&self, f: &LogicalFrameMsg) -> Result<LogicalInner> {
        let i = self.decode_raw(f)?;
        ensure(i.close.is_none(), "peer closed logical channel")?;
        Ok(i)
    }
    // Keep one authenticated media port request if the SDK frame arrives
    // before the service ACK (#550). It is consumed only after the ACK.
    // Frames before the channel key is established are not cached.
    fn remember_port(&mut self, slot: u8, frame: &[u8]) {
        if self.local != u32::from(slot) || self.early_port.is_some() {
            return;
        }
        if let Some(key) = &self.key {
            if let Ok(Some(request)) = sdk_control(key, frame, 2) {
                self.early_port = Some(request);
            }
        }
    }
    fn key(&self) -> Result<&[u8; 32]> {
        Ok(self.key.as_ref().ok_or("missing channel key")?)
    }
}
fn exchange(payload: Vec<u8>) -> LogicalInner {
    msg!(LogicalInner,kind:6,auth:msg!(AuthExchange,kind:1,payload:payload))
}
fn sync(a: &Account, service: &str, reply: bool) -> LogicalInner {
    let nonce = rand::random::<[u8; 8]>().to_vec();
    let digest = Sha256::new()
        .chain_update(&nonce)
        .chain_update(Sha256::digest(&a.uid))
        .finalize()
        .to_vec();
    msg!(LogicalInner,kind:5,sync:msg!(LogicalSync,service:service.into(),timeout_ms:if reply{10000}else{30000},trust:if service==NET||reply{16}else{48},uid_feature:msg!(UidFeature,nonce:nonce,digest:digest).encode_to_vec()))
}
/// The body of SDK control `kind` in `frame` (flag byte, then the packet), or None for
/// any other packet. Phones also send short unencrypted ones on this slot; they are
/// skipped, not an error (#487). Real HyperOS phones send PeerPortRequest (kind 2) in
/// clear on the authenticated KCP session too (#550), so accept both encrypted and
/// clear frames once they carry a valid 16-byte SDK control header and length.
fn sdk_control(key: &[u8; 32], frame: &[u8], kind: u8) -> Result<Option<Vec<u8>>> {
    let (flag, packet) = frame.split_first().ok_or("empty SDK frame")?;
    let encrypted = flag & 1 != 0;
    let clear = if encrypted {
        open(key, packet)?
    } else {
        packet.to_vec()
    };
    if clear.len() < 16 || clear[2] != kind {
        return Ok(None);
    }
    ensure(
        usize::from(u16::from_be_bytes([clear[4], clear[5]])) == clear.len(),
        "bad SDK length",
    )?;
    Ok(Some(clear[16..].to_vec()))
}
// Both network (4) and SDK (5) can carry a networking sync while the
// phone is waiting for a media port. PR #372 accepts prefixes 0 and 1
// on a request; only 0 can complete our own networking handshake.
fn networking(clear: &[u8]) -> Result<Option<NetworkingEnvelope>> {
    if !matches!(clear.first(), Some(0 | 1)) {
        return Ok(None);
    }
    let env = match NetworkingEnvelope::decode(&clear[1..]) {
        Ok(env) => env,
        Err(_) if clear[0] == 1 => return Ok(None), // unrelated SDK payload
        Err(err) => return Err(err.into()),
    };
    if (env.kind() == 1 && env.sync.is_some()) || (clear[0] == 0 && env.kind() == 2) {
        return Ok(Some(env));
    }
    Ok(None)
}

fn user(data: Vec<u8>) -> Vec<u8> {
    msg!(UserInfo,platform:2,package_name:b"org.xconnect.lab".to_vec(),user_data:data,version:1)
        .encode_to_vec()
}
pub struct Session {
    primary: Link,
    account: Arc<Account>,
    device: NetworkDevice,
    peer_id: String,
    peer_type: u64,
    network: Channel,
    ip: Ipv4Addr,
    peer: Ipv4Addr,
}
impl Session {
    pub async fn connect(
        account: Account,
        ip: Ipv4Addr,
        peer: SocketAddrV4,
        name: &str,
        rx: bool,
    ) -> Result<Self> {
        let primary = Link::connect(ip, peer).await?;
        // HyperOS 2 MiShare asks PC channels for P2P (0x20) and rejects/breaks
        // when the peer advertises only Wi-Fi LAN; advertise P2P first along
        // with the LAN media so phone→PC uses the existing KCP link directly.
        let nonce = rand::random::<[u8; 32]>().to_vec();
        let cred = msg!(DeviceCredential,signature:account.sign(&nonce),nonce:nonce,certificate:account.cert.clone());
        let mut device = msg!(NetworkDevice,name:name.into(),market_name:name.into(),device_type:account.kind,full_id:account.full.as_bytes().to_vec(),account_id:sha(&account.uid).into_bytes(),supported_medium:416,short_id:account.short().into(),lan_ip:ip.to_string().into_bytes(),lan_port:primary.port as u32,group:msg!(DeviceGroupOuter,version:1,group:msg!(DeviceGroupInner,kind:3,credential:cred)));
        // 与官方电脑端一致，始终声明完整的互传能力，否则新版 HyperOS 会在文件请求阶段直接拒绝
        let service = |app: &'static str, name: &'static str, data: Option<Vec<u8>>| {
            let mut s = msg!(DeviceService, app: app.into(), name: name.into(), status: 1);
            s.data = data;
            s
        };
        device.services = vec![
            service("com.xiaomi.mirror", "cast", Some(vec![1, 0, 0x40, 0x10])),
            service("com.miui.mishare.connectivity", "miLyraShare", None),
            service("pcmanager", "miLyraShare", None),
            service("pcmanager", "miLyraShareTransfer", None),
            service("pcmanager", "miShareBasic", None),
            service("com.milink.service", "NotificationTrans", None),
            service("com.milink.service", "publicMetadataVersion", Some(vec![0, 0])),
            service("com.milink.service", "cameraP2P", None),
            service("com.milink.service", "miHandoff", None),
        ];
        let _ = rx;
        let d = msg!(PhysicalDevice,short_id:account.short().as_bytes().to_vec(),version:1,account_id:device.account_id()[..4].to_vec(),device_type:account.kind,name:name.into(),supported_medium:32);
        let mut s = Self {
            primary,
            account: Arc::new(account),
            device,
            peer_id: String::new(),
            peer_type: 0,
            network: Channel::default(),
            ip,
            peer: *peer.ip(),
        };
        s.physical(msg!(PhysicalFrameInner,id:1,kind:1,sync_request:msg!(PhysicalSync,timestamp:now(),device:d,medium:32,medium_dup:32))).await?;
        dlog("physical sync sent");
        let (_, b) = s.next(1).await?;
        let other = PhysicalFrameInner::decode(&b[..])?
            .sync_reply
            .and_then(|r| r.device)
            .ok_or("missing device")?;
        dlog(format!("physical reply ok type={}", other.device_type()));
        s.peer_id =
            std::str::from_utf8(other.short_id().get(..8).ok_or("short device id")?)?.into();
        s.peer_type = other.device_type();
        s.network = s.join(NET, 1).await?;
        dlog("network join ok");
        s.net_send(4,s.network.remote as u8,msg!(NetworkingEnvelope,kind:1,sync:msg!(NetworkingSyncBody,version:1,device:s.device.clone()))).await?;
        let (_, reply) = s.next(4).await?;
        let reply = NetworkingReplyBody::decode(&reply[..])?;
        dlog(format!("networking reply status={}", reply.status()));
        if let Some(dev) = &reply.device {
            let services: Vec<String> = dev
                .services
                .iter()
                .map(|s| {
                    let data = s.data();
                    let hex = if data.is_empty() || data.len() > 32 {
                        String::new()
                    } else {
                        format!(":hex={}", hex::encode(data))
                    };
                    format!(
                        "{}:{}:status{}:data{}{}",
                        s.app(),
                        s.name(),
                        s.status(),
                        data.len(),
                        hex
                    )
                })
                .collect();
            dlog(format!(
                "peer device type={} model={} medium={} services=[{}]",
                dev.device_type(),
                dev.market_name(),
                dev.supported_medium(),
                services.join(",")
            ));
        }
        ensure(reply.status() == 0, "networking refused")?;
        Ok(s)
    }
    async fn mesh(&self, k: u8, b: Vec<u8>) -> Result<()> {
        let mut packet = vec![k << 3 | 1, 4];
        packet.extend(u16::try_from(b.len() + 4)?.to_be_bytes());
        packet.extend(b);
        self.primary.send(packet).await
    }
    async fn physical(&self, f: PhysicalFrameInner) -> Result<()> {
        self.mesh(
            1,
            msg!(PhysicalOuter,envelope:msg!(PhysicalEnvelope,frame:f)).encode_to_vec(),
        )
        .await
    }
    async fn net_send(&self, k: u8, slot: u8, msg: NetworkingEnvelope) -> Result<()> {
        let mut b = vec![slot];
        if k == 5 {
            b.push(1)
        }
        let mut clear = vec![0];
        msg.encode(&mut clear)?;
        b.extend(seal(self.network.key()?, &clear)?);
        self.mesh(k, b).await
    }
    // Keep servicing the physical heartbeat and networking requests during file I/O.
    async fn next(&mut self, want: u8) -> Result<(u8, Vec<u8>)> {
        self.next_with_port(want, None).await
    }
    async fn next_with_port(
        &mut self,
        want: u8,
        mut inbound: Option<&mut Channel>,
    ) -> Result<(u8, Vec<u8>)> {
        let mut hb = tokio::time::interval(Duration::from_secs(10));
        hb.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        hb.tick().await;
        loop {
            let got = tokio::select! {
                r = self.primary.recv() => Some(r),
                _ = hb.tick() => None,
                _ = tokio::time::sleep(Duration::from_secs(35)) => return Err("Lyra peer silent".into()),
            };
            let p = match got {
                Some(r) => r?,
                None => {
                    // Phone drops idle connections after ~5 min without inbound
                    // heartbeats, so keep the physical session warm.
                    self.physical(msg!(PhysicalFrameInner,id:0,kind:5,heartbeat:msg!(PhysicalHeartbeat,uptime_ms:now(),status:0))).await?;
                    continue;
                }
            };
            ensure(
                p.len() >= 4
                    && p[1] & 15 >= 4
                    && u16::from_be_bytes([p[2], p[3]]) as usize == p.len(),
                "invalid mesh",
            )?;
            let kind = p[0] >> 3;
            let b = p.get((p[1] & 15) as usize..).ok_or("invalid mesh header")?;
            if kind == 1 {
                let f = PhysicalOuter::decode(b)?
                    .envelope
                    .and_then(|e| e.frame)
                    .ok_or("no physical frame")?;
                ensure(f.close.is_none(), "phone closed session")?;
                if let Some(h) = f.heartbeat {
                    self.physical(msg!(PhysicalFrameInner,id:0,kind:5,heartbeat_ack:msg!(PhysicalHeartbeatAck,uptime_ms:now(),request_status:h.status(),request_uptime_ms:h.uptime_ms(),request_field4:0))).await?;
                } else if want == 1 && f.sync_reply.is_some() {
                    return Ok((1, f.encode_to_vec()));
                }
            } else if kind == 4 || kind == 5 {
                let offset = if kind == 5 { 2 } else { 1 };
                ensure(b.len() > offset, "short data frame")?;
                if let Some(key) = &self.network.key {
                    if let Ok(clear) = open(key, &b[offset..]) {
                        let Some(env) = networking(&clear)? else {
                            continue;
                        };
                        if let (1, Some(sync)) = (env.kind(), env.sync.as_ref()) {
                            self.net_send(kind,b[0],msg!(NetworkingEnvelope,kind:2,reply:msg!(NetworkingReplyBody,status:0,version:sync.version(),device:self.device.clone()))).await?;
                        } else if want == 4 && env.kind() == 2 {
                            return Ok((4, env.reply.ok_or("no reply")?.encode_to_vec()));
                        }
                        continue;
                    }
                }
                if want == 5 && kind == 4 {
                    // On mesh kind 4 the slot byte is followed directly by
                    // the ciphertext (there is no leading flag byte).
                    let mut v = vec![1];
                    v.extend_from_slice(&b[1..]);
                    return Ok((b[0], v));
                }
                if kind == 5 {
                    if want == 5 {
                        return Ok((b[0], b[1..].to_vec()));
                    }
                    if want == 2 {
                        if let Some(c) = inbound.as_deref_mut() {
                            c.remember_port(b[0], &b[1..]);
                        }
                    }
                }
            } else if kind == 2 && want == 2 {
                return Ok((2, b.to_vec()));
            }
        }
    }
    pub async fn maintain(&mut self) -> Result<()> {
        self.next(0).await.map(|_| ())
    }
    async fn frame(&mut self, inbound: Option<&mut Channel>) -> Result<LogicalFrameMsg> {
        let (_, b) = self.next_with_port(2, inbound).await?;
        Ok(LogicalOuter::decode(&b[..])?
            .envelope
            .and_then(|e| e.frame)
            .ok_or("missing logical frame")?)
    }
    async fn read(&mut self, c: &mut Channel, server: bool) -> Result<LogicalInner> {
        loop {
            let f = if server {
                self.frame(Some(c)).await?
            } else {
                self.frame(None).await?
            };
            if f.full() != c.full {
                continue;
            }
            c.peer = f.local();
            // The peer's logical id is always carried in its frame's `local`
            // field; `remote` echoes our own id. Using `remote` here made our
            // subsequent frames point at ourselves whenever the two ids
            // differed (HyperOS 2 assigns its server-side ids starting at 1).
            c.remote = f.local();
            return c.decode(&f);
        }
    }
    async fn write(&self, c: &Channel, i: LogicalInner) -> Result<()> {
        let mut b = i.encode_to_vec();
        if let Some(k) = &c.key {
            b = seal(k, &b)?
        }
        let f = msg!(LogicalFrameMsg,local:c.local,remote:c.remote,full:c.full,encrypted:c.key.is_some(),body:b);
        self.mesh(
            2,
            msg!(LogicalOuter,envelope:msg!(LogicalEnvelopeMsg,frame:f)).encode_to_vec(),
        )
        .await
    }
    async fn auth_in(&mut self, c: &mut Channel, server: bool) -> Result<Vec<u8>> {
        Ok(self
            .read(c, server)
            .await?
            .auth
            .and_then(|a| a.payload)
            .ok_or("no auth")?)
    }
    async fn join(&mut self, service: &str, local: u32) -> Result<Channel> {
        let mut c = Channel {
            local,
            full: random_id(),
            ..Default::default()
        };
        self.write(&c, sync(&self.account, service, false)).await?;
        dlog(format!("{service} sync sent"));
        ensure(
            self.read(&mut c, false).await?.kind() == 5,
            "logical sync refused",
        )?;
        dlog(format!(
            "logical sync ok local={} peer={} remote={} full={:08x}",
            c.local, c.peer, c.remote, c.full
        ));
        let id = self.peer_id.clone();
        let account = self.account.clone();
        let mut auth = auth::Handshake::new(&account, self.peer_type, &id)?;
        self.write(&c, exchange(auth.hello())).await?;
        dlog("auth hello sent");
        let finish = auth.client_finish(&self.auth_in(&mut c, false).await?)?;
        self.write(&c, exchange(finish)).await?;
        c.key = Some(auth.confirm(&self.auth_in(&mut c, false).await?)?);
        dlog("auth ok");
        // `medium: 128` (Wi-Fi LAN) is required by HyperOS 2: leaving it and
        // the field unset makes MiShare reject the channel as medium type 256.
        let (data, trust) = if service == NET {
            (vec![], 16)
        } else {
            (user(express::initial()), 48)
        };
        dlog(format!("{service} request trust={trust} data={} bytes", data.len()));
        self.write(&c,msg!(LogicalInner,kind:1,service_request:msg!(ServiceRequest,version:1,service:service.into(),user_data:data,trust:trust,timeout_ms:30000,medium:128,flag:1))).await?;
        let response = self
            .read(&mut c, false)
            .await?
            .service_response
            .ok_or("service refused")?;
        if response.status() != 0 {
            let data = response.user_data();
            let text = String::from_utf8_lossy(data)
                .chars()
                .filter(|c| !c.is_control() || *c == ' ')
                .take(400)
                .collect::<String>();
            let hex = if data.len() <= 256 {
                hex::encode(data)
            } else {
                hex::encode(&data[..256])
            };
            dlog(format!(
                "{service} declined status={} user_data={} bytes text={text} hex={hex}",
                response.status(),
                data.len()
            ));
            return Err("service declined".into());
        }
        dlog("service accepted");
        self.write(&c, msg!(LogicalInner,kind:3,ack:LogicalAck::default()))
            .await?;
        Ok(c)
    }
    async fn accept_channel(&mut self) -> Result<Channel> {
        dlog("accept_channel: waiting for phone sync");
        let (c, service) = loop {
            let f = self.frame(None).await?;
            if f.encrypted() {
                // Phone closes the finished SHARE logical channel with an
                // encrypted LOGI disconnect on the same physical session;
                // skip it so the session stays usable for the next transfer.
                continue;
            }
            let c = Channel {
                local: 128,
                remote: f.local(),
                peer: f.local(),
                full: f.full(),
                key: None,
                early_port: None,
            };
            let i = c.decode_raw(&f)?;
                if let Some(close) = &i.close {
                    dlog(format!(
                        "accept_channel: phone closed channel kind={} reason={} full={:08x}",
                        i.kind(),
                        close.reason(),
                        c.full
                    ));
                    continue;
                }
                if let Some(s) = i.sync {
                    dlog(format!(
                        "accept_channel: sync service={} local={} remote={} full={:08x}",
                        s.service(),
                        c.local,
                        c.remote,
                        c.full
                    ));
                    if matches!(s.service(), SHARE | "pcmanager:miLyraShareTransfer") {
                        break (c, s.service().to_owned());
                    }
                    // Other auxiliary services: decline explicitly instead of
                    // silently ignoring the sync (which makes the phone drop the
                    // whole physical connection after ~10s).
                    match timeout(
                        Duration::from_secs(8),
                        self.decline_channel(c, s.service()),
                    )
                    .await
                    {
                        Ok(Ok(())) => {}
                        Ok(Err(e)) => dlog(format!("accept_channel: decline {} failed: {e}", s.service())),
                        Err(_) => dlog(format!("accept_channel: decline {} timed out", s.service())),
                    }
                }
        };
        timeout(Duration::from_secs(45), self.authenticate(c, service))
            .await
            .map_err(|_| "the phone did not finish signing in")?
    }
    async fn decline_channel(&mut self, mut c: Channel, service: &str) -> Result<()> {
        self.write(&c, sync(&self.account, service, true)).await?;
        let id = self.peer_id.clone();
        let account = self.account.clone();
        let mut auth = auth::Handshake::new(&account, self.peer_type, &id)?;
        let response = auth.server_reply(&self.auth_in(&mut c, true).await?)?;
        self.write(&c, exchange(response)).await?;
        let (response, key, _inline) = auth.server_finish(&self.auth_in(&mut c, true).await?)?;
        self.write(&c, exchange(response)).await?;
        c.key = Some(key);
        let r = self.read(&mut c, true).await?;
        let req = r.service_request.ok_or("no service request")?;
        dlog(format!(
            "accept_channel: declining {} ({} bytes)",
            req.service(),
            req.user_data().len()
        ));
        self.write(&c, msg!(LogicalInner,kind:2,service_response:msg!(ServiceResponse,status:1,user_data:vec![],version:1))).await
    }
    async fn authenticate(&mut self, mut c: Channel, service: String) -> Result<Channel> {
        dlog("authenticate: sending sync reply");
        self.write(&c, sync(&self.account, &service, true)).await?;
        let id = self.peer_id.clone();
        let account = self.account.clone();
        let mut auth = auth::Handshake::new(&account, self.peer_type, &id)?;
        let response = auth.server_reply(&self.auth_in(&mut c, true).await?)?;
        dlog("authenticate: server_reply sent");
        self.write(&c, exchange(response)).await?;
        let (response, key, inline) = auth.server_finish(&self.auth_in(&mut c, true).await?)?;
        dlog(format!("authenticate: server_finish sent (inline {} bytes)", inline.len()));
        self.write(&c, exchange(response)).await?;
        c.key = Some(key);
        let r = if inline.is_empty() {
            self.read(&mut c, true).await?
        } else {
            LogicalInner::decode(&inline[..])?
        };
        ensure(
            r.service_request.is_some_and(|r| r.service() == service),
            "wrong service",
        )?;
        dlog(format!("authenticate: service_request={service} -> status 0"));
        self.write(&c,msg!(LogicalInner,kind:2,service_response:msg!(ServiceResponse,status:0,user_data:user(vec![]),version:1))).await?;
        ensure(
            matches!(self.read(&mut c, true).await?.kind(), 2 | 3),
            "service not acknowledged",
        )?;
        dlog("authenticate: acknowledged");
        Ok(c)
    }
    async fn control(&self, c: &Channel, kind: u8, v: impl Message) -> Result<()> {
        let mut b = vec![16, 0, kind, 16];
        b.extend(u16::try_from(v.encoded_len() + 16)?.to_be_bytes());
        b.resize(16, 0);
        v.encode(&mut b)?;
        let mut packet = vec![c.peer.try_into()?];
        packet.extend(seal(c.key()?, &b)?);
        // HyperOS 2 (Lyra 4.x) expects SDK control on the kind-4 payload
        // channel; kind 5 is rejected there as an unknown data type.
        self.mesh(4, packet).await
    }
    async fn sdk(&mut self, c: &Channel, kind: u8) -> Result<Vec<u8>> {
        loop {
            let (slot, b) = self.next(5).await?;
            if u32::from(slot) != c.local {
                continue;
            }
            if let Some(body) = sdk_control(c.key()?, &b, kind)? {
                return Ok(body);
            }
        }
    }
    pub async fn outbound(&mut self) -> Result<express::Media> {
        // Use a logical id unlikely to collide with the small ids (2, 3, ...)
        // HyperOS 2 phones allocate for their own client channels such as
        // universalClipboard on the same physical connection.
        let c = self.join(SHARE, 50).await?;
        dlog("share channel joined");
        let id = random_id() as u64;
        let key = rand::random::<[u8; 32]>();
        self.control(
            &c,
            2,
            msg!(PeerPortRequest,id:id,version:1,full:c.full as u64,key:key.to_vec()),
        )
        .await?;
        dlog("peer port requested");
        let r = PeerPortResponse::decode(&self.sdk(&c, 3).await?[..])?;
        dlog(format!("peer port reply port={}", r.port()));
        ensure(r.request_id() == id && r.port() != 0, "invalid peer port")?;
        let link =
            Link::connect(self.ip, SocketAddrV4::new(self.peer, r.port().try_into()?)).await?;
        express::Media::client(link, key, r.sdk_id()).await
    }
    pub async fn inbound(&mut self) -> Result<express::Media> {
        let mut c = self.accept_channel().await?;
        dlog("inbound: logical channel ready, waiting for media port request");
        let request = self.port_request(&mut c).await?;
        dlog("inbound: got media port request");
        self.media((c, request)).await
    }
    async fn port_request(&mut self, c: &mut Channel) -> Result<Vec<u8>> {
        if let Some(request) = c.early_port.take() {
            dlog("inbound: using early media port request");
            return Ok(request);
        }
        timeout(Duration::from_secs(30), self.sdk(c, 2))
            .await
            .map_err(|_| "the phone did not ask for a media port")?
    }
    async fn media(&mut self, (c, request): (Channel, Vec<u8>)) -> Result<express::Media> {
        let s = UdpSocket::bind((self.ip, 0)).await?;
        let port = s.local_addr()?.port();
        timeout(Duration::from_secs(30), async {
            let r = PeerPortRequest::decode(&request[..])?;
            let key = r.key().try_into()?;
            let id = random_id();
            self.control(
                &c,
                3,
                msg!(PeerPortResponse,request_id:r.id(),sdk_id:id,port:port as u32,version:1),
            )
            .await?;
            express::Media::server(Link::accept(s, self.peer).await?, key, id).await
        })
        .await
        .map_err(|_| format!("the phone did not reach UDP port {port} on this PC (firewall?)"))?
    }
}
#[test]
fn sync_prefix_is_not_a_successful_reply() -> Result<()> {
    assert!(networking(&[1, 255])?.is_none());
    let mut sync = vec![1];
    msg!(NetworkingEnvelope,kind:1,sync:msg!(NetworkingSyncBody,version:19)).encode(&mut sync)?;
    for prefix in [1, 0, 2] {
        sync[0] = prefix;
        assert_eq!(networking(&sync)?.is_some(), prefix < 2);
    }
    let mut reply = vec![1];
    msg!(NetworkingEnvelope,kind:2,reply:msg!(NetworkingReplyBody,status:0)).encode(&mut reply)?;
    assert!(networking(&reply)?.is_none());
    reply[0] = 0;
    assert_eq!(networking(&reply)?.unwrap().kind(), 2);
    Ok(())
}

#[test]
fn sdk_control_skips_unencrypted_frames() {
    let key = [7; 32];
    let packet = |kind: u8| {
        let mut b = vec![16, 0, kind, 16, 0, 18];
        b.resize(16, 0);
        b.extend([8, 1]);
        b
    };
    let sealed = |kind| [vec![1], seal(&key, &packet(kind)).unwrap()].concat();
    let clear = |kind| [vec![0], packet(kind)].concat();
    let read = |frame: &[u8], kind| sdk_control(&key, frame, kind).unwrap();
    // What a phone sent before its port reply (#487).
    assert_eq!(read(&[0, 1, 2, 3], 3), None);
    assert_eq!(read(&sealed(3), 3), Some(vec![8, 1]));
    assert_eq!(read(&clear(3), 3), Some(vec![8, 1]));
    assert_eq!(read(&sealed(4), 3), None);
    assert_eq!(read(&sealed(2), 2), Some(vec![8, 1]));
    assert_eq!(
        read(&clear(2), 2),
        Some(vec![8, 1]),
        "HyperOS phones send PeerPortRequest in clear (#550)"
    );
    assert!(sdk_control(&[8; 32], &sealed(3), 3).is_err());

    let mut c = Channel {
        local: 128,
        ..Default::default()
    };
    c.remember_port(128, &sealed(2));
    assert!(c.early_port.is_none());
    c.key = Some(key);
    c.remember_port(127, &sealed(2));
    c.remember_port(128, &sealed(3));
    assert!(c.early_port.is_none());
    c.remember_port(128, &clear(2));
    assert_eq!(c.early_port, Some(vec![8, 1]));
    c.early_port = None;
    c.remember_port(128, &sealed(2));
    assert_eq!(c.early_port, Some(vec![8, 1]));
}
