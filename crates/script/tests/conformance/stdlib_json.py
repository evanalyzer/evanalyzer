import json

d = {"name": "lane 1", "area": 12.5, "count": 3, "ok": True, "none": None, "tags": ["a", "b"], "nested": {"x": [1, 2.0]}}
s = json.dumps(d)
print(s)
print(json.dumps(d, indent=2))
print(json.dumps({"b": 1, "a": 2}, sort_keys=True), json.dumps([]), json.dumps({}), json.dumps((1, 2)))
print(json.dumps("é ü\n\"q\""), json.dumps("é", ensure_ascii=False))
print(json.dumps(1e20), json.dumps(0.1), json.dumps(float("nan")), json.dumps(-float("inf")))
print(json.dumps({1: "a", 2.5: "b", True: "c", None: "d"}))
print(json.dumps([1, 2], separators=(",", ":")), json.dumps({"a": [1, {"b": []}]}, indent="\t"))
back = json.loads(s)
print(back == d, back["nested"]["x"], type(back["count"]).__name__, type(back["area"]).__name__)
print(json.loads('[1, 2.5, "x", true, false, null, {"k": {}}]'))
print(json.loads('{"z": 1, "a": 2}'))
try:
    json.dumps({"s": {1, 2}})
except TypeError as e:
    print(e)
try:
    json.loads("{bad")
except ValueError:
    print("bad json")
