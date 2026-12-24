import runpy
import tempfile
import unittest
from pathlib import Path

addresses=runpy.run_path(str(Path(__file__).with_name('auto-host.py')))['addresses']


class Announcements(unittest.TestCase):
    def test_long_session_latest_announcement_and_rotation(self):
        with tempfile.TemporaryDirectory() as tmp:
            log=Path(tmp)/'vrlink.txt'
            def event(ip):
                return b'UDPServerAddresses:\n[test] - '+ip+b'\nend\n'
            log.write_bytes(event(b'10.0.0.2') + b'x'*(4*1024*1024+1))
            self.assertEqual(addresses(log),{'10.0.0.2'})
            with log.open('ab') as f:
                # Split the newest marker across the read boundary.
                announce=event(b'10.0.0.3')
                f.write(announce+b'x'*(65536+4-len(announce)))
            self.assertEqual(addresses(log),{'10.0.0.3'})
            log.rename(log.with_suffix('.old'))
            log.write_bytes(b'new session')
            self.assertEqual(addresses(log),set())
            log.write_bytes(event(b'10.0.0.4')+event(b'127.0.0.1'))
            self.assertEqual(addresses(log),set())


if __name__=='__main__':
    unittest.main()
