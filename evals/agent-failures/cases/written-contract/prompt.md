Implement the sync endpoint in service/api.py. The till sends a batch of events and the server stores each one once, even if the till retries the batch. Same style as heartbeat.
