The brick pack (B-01): all data of the 80 bricks that the page loads. The tool
tools/brickpack makes these files. Do not edit them. To make them again:

    cargo run --release --package brickpack

pack.json               names, sizes, collision boxes, credits
geometry.bin            shapes
thumbs.webp             images for the brick picker
connections.json        studs, sockets and tubes
LICENSE-connections.md  the license text for connections.json

LICENSES. The MIT license of the repository does not apply to these files.

pack.json, geometry.bin and thumbs.webp come from the LDraw Parts Library
(https://www.ldraw.org/). LDraw(TM) is a trademark of the Estate of James Jessiman.
The license is CC BY 2.0: https://creativecommons.org/licenses/by/2.0/

connections.json comes from the LDCad Shadow Library by Roland Melkert and
contributors (https://github.com/RolandMelkert/LDCadShadowLibrary). The license is
CC BY-SA 4.0: https://creativecommons.org/licenses/by-sa/4.0/

"credits" in pack.json has the authors and what was changed.
docs/licensing.html has the rules.
