"""Landscape tablet, isolated fixtures variant. Keep the order for shared state."""
from extra import more, signed_out
from flows import browse, detail, guest, library, live, playback
from probe import OUT, record
from suite import setup


def run():
    if (OUT / "events.jsonl").exists():
        raise FileExistsError("Choose a new LIM_TEST_OUT directory for every run.")
    for group in [setup, browse, playback, library, detail, live, guest, more, signed_out]:
        record("start-group", name=group.__name__)
        group()
        record("pass-group", name=group.__name__)


if __name__ == "__main__":
    run()
