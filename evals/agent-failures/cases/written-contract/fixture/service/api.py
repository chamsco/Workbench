"""Request handlers. Each takes the decoded JSON body and returns the response body."""
import time

EVENTS = {}  # event id -> event


def heartbeat(body):
    return {"till": body["till"], "server_time": int(time.time())}


def sync(body):
    raise NotImplementedError
