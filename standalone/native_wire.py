"""Host adapter for exercising the exact embedded wire codec over HTTP."""
import ctypes as C
import json
from urllib.request import Request

OPEN = C.CFUNCTYPE(C.c_int, C.c_void_p, C.c_char_p, C.c_char_p, C.c_void_p, C.c_size_t)
READ = C.CFUNCTYPE(C.c_int, C.c_void_p, C.c_void_p, C.c_size_t)
CLOSE = C.CFUNCTYPE(None, C.c_void_p)
SINK = C.CFUNCTYPE(C.c_bool, C.c_void_p, C.c_void_p, C.c_size_t)


class Transport(C.Structure):
    _fields_ = [("context", C.c_void_p), ("open", OPEN), ("read", READ), ("close", CLOSE)]


def request(library, client, method, payload, limit, truncate=False):
    native = C.CDLL(str(library))
    native.anki_wire_request.argtypes = [C.POINTER(Transport), C.c_char_p, C.c_char_p,
                                         C.c_char_p, C.c_size_t, C.c_size_t, SINK, C.c_void_p]
    native.anki_wire_request.restype = C.c_bool
    response = None
    chunks = []

    @OPEN
    def connect(_, method, header, data, length):
        nonlocal response
        try:
            response = client.opener.open(Request(client.endpoint + "/sync/" + method.decode(),
                data=C.string_at(data, length), headers={"anki-sync": header.decode()}, method="POST"), timeout=30)
            return response.status
        except Exception:
            return -1

    @READ
    def read(_, buffer, capacity):
        try:
            data = response.read(min(capacity, 137))  # force fragmented streams
            if truncate and len(data) < 137:
                data = data[:-1]
            C.memmove(buffer, data, len(data))
            return len(data)
        except Exception:
            return -1

    @CLOSE
    def close(_):
        if response is not None:
            response.close()

    @SINK
    def sink(_, data, length):
        chunks.append(C.string_at(data, length))
        return True

    transport = Transport(None, connect, read, close)
    header = json.dumps({"v": 11, "k": client.key, "s": client.session, "c": "InkBoy-dev"}).encode()
    body = json.dumps(payload).encode()
    success = native.anki_wire_request(C.byref(transport), method.encode(), header,
                                        body, len(body), limit, sink, None)
    return success, b"".join(chunks)
