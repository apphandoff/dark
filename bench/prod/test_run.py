import tempfile
import unittest
from unittest.mock import patch
from pathlib import Path
from PIL import Image
import run
import audit


class Observer(unittest.TestCase):
    def test_only_scalar_primitives(self):
        audit.validate({"view":1,"steps":[{"op":"type","arg":"abc"},{"op":"press","arg":"Enter"}]})
        for action in ({"op":"type","arg":["a","b"]},{"op":"edit"},{"op":"drag","path":[1,2]},{"op":"click","arg":"x"}):
            with self.assertRaises(ValueError):
                audit.validate({"view":1,"steps":[action]})
        with self.assertRaises(ValueError):
            audit.validate({"view":1,"layout":[]})

    def test_strip(self):
        with tempfile.TemporaryDirectory() as d:
            folder=Path(d)
            frames=folder/"frames"
            frames.mkdir()
            for n in range(17):
                Image.new("RGB",(300,400),(n*10,0,0)).save(frames/("%04d.png"%n))
            run.strips(folder)
            with Image.open(folder/"strip.png") as board:
                self.assertEqual(board.getpixel((0,0)),(0,0,0))
                self.assertEqual(board.getpixel((1260,764)),(160,0,0))

    def test_previous_window_protected(self):
        with patch.object(run.USER,"EnumWindows",side_effect=lambda callback,_:callback(88,0)), patch.object(run,"owner",side_effect=Exception("queried previous target")):
            self.assertEqual(run.candidates({99},"draft",[88]),[])

    def test_abort_interrupt_on_focus_loss(self):
        with patch.object(run.USER,"GetForegroundWindow",return_value=90), patch.object(run.USER,"SendInput") as send:
            with self.assertRaises(RuntimeError):
                run.interrupt(89,130)
            send.assert_not_called()


if __name__=="__main__":
    unittest.main()
