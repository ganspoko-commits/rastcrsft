import tempfile
import unittest
from pathlib import Path
import json
from unittest.mock import patch
import build_module


class RecipeTests(unittest.TestCase):
    def test_bad_recipes(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(build_module, "ROOT", Path(tmp)):
            root = Path(tmp)
            (root / "Cargo.toml").touch()
            (root / "Cargo.lock").touch()
            valid = dict(schema=1, abi="base.sample.v1", name="custom", crate=".")
            for change in (dict(crate=".."), dict(name="../lib"), dict(schema=True),
                           dict(abi="unknown"), dict(command="ignored")):
                (root / "b.json").write_text(json.dumps(valid | change))
                with self.assertRaises(ValueError):
                    build_module.config("b.json")
            (root / "b.json").write_text(json.dumps(valid))
            self.assertEqual(build_module.config("b.json"), (valid, root))

    def test_empty(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "empty.wasm").touch()
            with self.assertRaises(ValueError):
                build_module.package(root / "empty.wasm", {}, root / "out")
            self.assertFalse((root / "out").exists())


if __name__ == "__main__":
    unittest.main()
