from pathlib import Path

edge = Path('build/edge')
resources = [('CHANGELOG.md', '.'), ('now-playing-lyrics.html', '.'), ('LICENSE', 'licenses')]
for pattern in ('*.dll','*.ico','LICENSE.txt','NOTICE.txt','Upgrade.exe','Tray.exe','LumaCue.Panel.exe'):
    resources.extend((str(file), 'edge') for file in sorted(edge.glob(pattern)))
resources.append((str(edge / 'THIRD_PARTY.txt'), 'licenses'))
modules = [
        'winrt.windows.media',
        'winrt.windows.media.control',
        'winrt.windows.storage.streams',
        'winrt.windows.foundation',
        'winrt.windows.foundation.collections',
]
graph = Analysis(['lumacue.pyw'], datas=resources, hiddenimports=modules, excludes=['pystray','plyer'])
bundle = PYZ(graph.pure)
exe = EXE(bundle, graph.scripts, graph.binaries, graph.datas, [],
          name='LumaCue', icon=str(edge / 'LumaCue.ico'), console=False, upx=False)
