"""Convert a local match log, or a private server archive, to CSV for route analysis."""
import argparse
import csv
import gzip
import json
import os
import sys
import urllib.request
from pathlib import Path
from uuid import UUID


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


def export(lines, out, *, game_id=None, player_id=None):
    writer = csv.writer(out)
    writer.writerow(("game_id", "timestamp_ms", "player_id", "segment", "team",
                     "dimension", "x", "y", "z", "vehicle", "vehicle_id"))
    for data in lines:
        frame = json.loads(data)
        if game_id and UUID(frame["gameId"]) != game_id:
            raise ValueError("Unexpected game ID")
        for p in frame["players"]:
            if player_id and UUID(p["playerId"]) != player_id:
                continue
            writer.writerow((frame["gameId"], frame["timestampMs"], p["playerId"], p["segment"],
                             p["team"], p["dimension"], p["x"], p["y"], p["z"],
                             p.get("vehicle", ""), p.get("vehicleId", "")))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--file", type=Path, help="Local positions.ndjson or positions.ndjson.gz")
    source.add_argument("--game", type=UUID, help="Completed match UUID on svocraft.xyz")
    parser.add_argument("--player", type=UUID, help="Only export this player")
    parser.add_argument("--out", type=Path, help="New CSV file. Default is stdout.")
    args = parser.parse_args()
    if args.game:
        token = os.environ.get("METRICS_INGEST_SECRET")
        if not token:
            parser.error("METRICS_INGEST_SECRET is required for server downloads")
        request = urllib.request.Request(
            f"https://svocraft.xyz/api/metrics/positions/{args.game}",
            headers={"Authorization": f"Bearer {token}"},
        )
        stream = urllib.request.build_opener(NoRedirect()).open(request, timeout=90)
    else:
        stream = args.file.open("rb")
    with stream:
        lines = gzip.GzipFile(fileobj=stream) if args.game or args.file.suffix == ".gz" else stream
        with lines:
            if args.out:
                with args.out.open("x", encoding="utf-8", newline="") as out:
                    export(lines, out, game_id=args.game, player_id=args.player)
            else:
                export(lines, sys.stdout, game_id=args.game, player_id=args.player)


if __name__ == "__main__":
    main()
