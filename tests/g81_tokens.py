"""BACK-08. A fixed, verified TLS client for the loopback Sales fixture only.

SqlClient checks the recovery deadline separately. Here we compare a whole
known result, including DONEINPROC flags which a reader does not expose.
No capture files, arbitrary targets, query input or external credentials.
"""
import socket
import ssl
import struct
import time

from g5_load import require

PRELOGIN = bytes.fromhex("00 0010 0006 01 0016 0001 04 0017 0001 ff 0f0000010000 01 00")
HEADERS = struct.pack("<IIHQI", 22, 18, 2, 0, 1)
COLLATION = bytes.fromhex("0904d00034")
DONE = struct.pack("<BHHQ", 0xfd, 0, 0, 0)
PAGE = ("SELECT TOP (@take) o.Id AS OrderId, c.Id AS CustomerId, c.Name AS Name, "
        "ISNULL(c.SortKey, 0) AS RankKey, o.Paid AS Paid FROM dbo.Customers AS c "
        "INNER JOIN dbo.Orders AS o ON c.Id = o.CustomerId ORDER BY o.Id ASC")


def frame(kind, data):
    require(0 < len(data) <= 4088, "unexpected lab packet size")
    return struct.pack(">BBHHBB", kind, 1, len(data)+8, 0, 1, 0) + data


def message(read, expected=4):
    def exact(n):
        data = bytearray()
        while len(data) < n:
            chunk = read(n-len(data))
            require(chunk, "incomplete lab response")
            data.extend(chunk)
        return bytes(data)

    data = bytearray()
    for _ in range(32):
        kind, flags, size, _, _, _ = struct.unpack(">BBHHBB", exact(8))
        require(kind == expected and 8 < size <= 4096 and flags in (0, 1), "lab frame")
        data.extend(exact(size - 8))
        if flags == 1:
            return bytes(data)
    raise RuntimeError("lab response too long")


class LocalTls:
    """TDS 7.4 encapsulates TLS until the handshake has finished."""
    def __init__(self, sock, ca):
        self.raw = sock
        self.incoming, self.outgoing = ssl.MemoryBIO(), ssl.MemoryBIO()
        context = ssl.create_default_context(cafile=ca)
        context.minimum_version = context.maximum_version = ssl.TLSVersion.TLSv1_2
        self.tls = context.wrap_bio(self.incoming, self.outgoing, server_hostname="localhost")
        sock.sendall(frame(0x12, PRELOGIN))
        require(message(sock.recv) == PRELOGIN, "G7 encryption negotiation")
        for _ in range(16):
            try:
                self.tls.do_handshake()
            except ssl.SSLWantReadError:
                self.flush(handshake=True)
                self.incoming.write(message(sock.recv, 0x12))
            else:
                self.flush(handshake=True)
                return
        raise RuntimeError("TLS did not complete")

    def flush(self, handshake=False):
        if self.outgoing.pending:
            data = self.outgoing.read()
            self.raw.sendall(frame(0x12, data) if handshake else data)

    def read(self, size):
        while True:
            try:
                return self.tls.read(size)
            except ssl.SSLWantReadError:
                self.flush()
                data = self.raw.recv(16384)
                require(data, "early TLS close")
                self.incoming.write(data)

    def exchange(self, kind, data):
        request = frame(kind, data)
        require(self.tls.write(request) == len(request), "partial lab request")
        self.flush()
        return message(self.read)


def login7(password):
    # Generated one-time lab login. LOGIN7 strings count UTF-16 code units.
    data = bytearray(94)
    struct.pack_into("<II", data, 4, 0x74000004, 4096)
    for index, value in ((40, "lab"), (44, password), (68, "Sales")):
        raw = value.encode("utf-16-le")
        struct.pack_into("<HH", data, index, len(data), len(raw)//2)
        if index == 44:
            raw = bytes((((b & 15) << 4) | (b >> 4)) ^ 0xa5 for b in raw)
        data.extend(raw)
    struct.pack_into("<I", data, 0, len(data))
    return data


def rpc():
    def text(s):
        data = s.encode("utf-16-le")
        return b"\0\0\xe7" + struct.pack("<H", 8000) + COLLATION + struct.pack("<H", len(data)) + data
    arg = b"\x05" + "@take".encode("utf-16-le") + b"\0\x26\x04\x04" + struct.pack("<i", 256)
    return HEADERS + struct.pack("<HHH", 0xffff, 10, 0) + text(PAGE) + text("@take int") + arg


def expected_page():
    data = bytearray(b"\x81\x05\0")
    for name, typ in (("OrderId", b"\x38"), ("CustomerId", b"\x38"),
                      ("Name", b"\xe7\x64\0"+COLLATION), ("RankKey", b"\x38"), ("Paid", b"\x68\x01")):
        data.extend(struct.pack("<IH", 0, int(name in ("Name", "Paid"))))
        data.extend(typ + bytes([len(name)]) + name.encode("utf-16-le"))
    for i in range(1, 257):
        k = (i+1)//2
        name = {1: None, 2: "Huế", 3: "Đà Nẵng"}.get(k, f"customer-{k}")
        data.extend(struct.pack("<Bii", 0xd1, i, k))
        if name is None:
            data.extend(b"\xff\xff")
        else:
            raw = name.encode("utf-16-le")
            data.extend(struct.pack("<H", len(raw)) + raw)
        data.extend(struct.pack("<i", {1: 0, 3: 1}.get(k, k)))
        data.extend((b"\0", b"\x01\x01", b"\x01\0")[i % 3])
    return data


def check_page(reply, state):
    require(len(reply) >= 31 and reply[:-31] == expected_page(), "wrong G7 J1 rows or schema")
    kind, flags, command, rows = struct.unpack("<BHHQ", reply[-31:-18])
    require((kind, command) == (0xff, 0xc1), "missing SELECT DONEINPROC")
    require((flags, rows) == ((1, 0) if state == "ON" else (17, 256)), "wrong DONE_COUNT")
    require(reply[-18:] == struct.pack("<BIBHHQ", 0x79, 0, 0xfe, 0, 0, 0), "RPC completion")
    return dict(state=state, token="DONEINPROC", flags=flags, reported=rows, verified_rows=256)


def recover(service, start):
    client = service.client
    observations = []
    with socket.create_connection(("127.0.0.1", int(client["POSQL_PORT"])), timeout=5) as sock:
        tls = LocalTls(sock, client["SSL_CERT_FILE"])
        ack = tls.exchange(0x10, login7(client["POSQL_PASSWORD"]))
        require(ack.startswith(b"\xe3") and ack.endswith(DONE) and b"\xad" in ack, "G7 login")
        for state in ("initial", "ON", "OFF"):
            if state != "initial":
                sql = f"SET NOCOUNT {state}".encode("utf-16-le")
                require(tls.exchange(1, HEADERS+sql) == DONE, "SET failed")
            result = check_page(tls.exchange(3, rpc()), state)
            result["elapsed_ms"] = (time.monotonic() - start)*1000
            observations.append(result)
    require(observations[0]["elapsed_ms"] <= 10_000, "token recovery deadline")
    return observations
