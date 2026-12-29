import pytest

from json_schema_gen.loader import InputError, load_file, load_samples


def test_json_object_is_one_sample(tmp_path):
    path = tmp_path / "one.json"
    path.write_text('{"a": 1}', encoding="utf-8")
    assert load_file(str(path)) == [{"a": 1}]


def test_json_array_contributes_each_element(tmp_path):
    path = tmp_path / "many.json"
    path.write_text('[{"a": 1}, {"a": 2}, null]', encoding="utf-8")
    assert load_file(str(path)) == [{"a": 1}, {"a": 2}, None]


def test_json_scalar_is_one_sample(tmp_path):
    path = tmp_path / "scalar.json"
    path.write_text("42", encoding="utf-8")
    assert load_file(str(path)) == [42]


def test_jsonl_skips_blank_lines(tmp_path):
    path = tmp_path / "events.jsonl"
    path.write_text('{"a": 1}\n\n   \n{"a": 2}\n', encoding="utf-8")
    assert load_file(str(path)) == [{"a": 1}, {"a": 2}]


def test_ndjson_suffix_is_jsonl(tmp_path):
    path = tmp_path / "x.ndjson"
    path.write_text("[1]\n[2]\n", encoding="utf-8")
    assert load_file(str(path)) == [[1], [2]]


def test_utf8_bom_is_stripped(tmp_path):
    path = tmp_path / "bom.json"
    path.write_bytes(b'\xef\xbb\xbf{"a": 1}')
    assert load_file(str(path)) == [{"a": 1}]


def test_empty_json_array_contributes_no_samples(tmp_path):
    path = tmp_path / "empty.json"
    path.write_text("[]", encoding="utf-8")
    assert load_file(str(path)) == []


def test_load_samples_merges_files_in_order(tmp_path):
    a = tmp_path / "a.jsonl"
    b = tmp_path / "b.json"
    a.write_text('{"i": 1}\n{"i": 2}\n', encoding="utf-8")
    b.write_text('[{"i": 3}]', encoding="utf-8")
    assert load_samples([str(a), str(b)]) == [{"i": 1}, {"i": 2}, {"i": 3}]


def test_load_samples_without_any_sample_is_an_error(tmp_path):
    empty = tmp_path / "empty.json"
    empty.write_text("[]", encoding="utf-8")
    with pytest.raises(InputError, match="no JSON samples found"):
        load_samples([str(empty)])


def test_invalid_json_reports_line_and_column(tmp_path):
    path = tmp_path / "bad.json"
    path.write_text('{\n  "a": \n}', encoding="utf-8")
    with pytest.raises(InputError, match=r"invalid JSON in .*bad\.json: .*line 3"):
        load_file(str(path))


def test_invalid_jsonl_line_reports_line_number(tmp_path):
    path = tmp_path / "bad.jsonl"
    path.write_text('{"a": 1}\n{"broken": \n', encoding="utf-8")
    with pytest.raises(InputError, match="invalid JSON on line 2"):
        load_file(str(path))


def test_missing_file_is_an_error(tmp_path):
    with pytest.raises(InputError, match="cannot read"):
        load_file(str(tmp_path / "nope.json"))


def test_directory_is_an_error(tmp_path):
    with pytest.raises(InputError, match="cannot read"):
        load_file(str(tmp_path))


def test_invalid_utf8_is_an_error(tmp_path):
    path = tmp_path / "bad.json"
    path.write_bytes(b"\xff\xfe\x00")
    with pytest.raises(InputError, match="UTF-8"):
        load_file(str(path))
