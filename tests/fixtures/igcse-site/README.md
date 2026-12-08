# Original website authoring fixture

This HTML, CSS, SVG illustration and tiny generated video are original Webryft
test assets under the repository's MIT licence. They are not an examination
paper, Cambridge material or an affiliated organisation's branding.

The one-second, silent VP9 clip is generated offline:

```powershell
ffmpeg -f lavfi -i color=c=0x428e8b:s=320x120:d=1 -c:v libvpx-vp9 -an media/coast.webm
```

The authoring harness copies this folder before editing. Only the heading's
text and its element color are expected to change; all other source bytes,
the external stylesheet and relative assets must remain unchanged.
