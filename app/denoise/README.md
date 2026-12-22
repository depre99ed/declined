# Suppression de bruit

Moteur local de Declined, sans dépendance : Rust → WebAssembly SIMD, exécuté dans le fil audio de l'appli.
Réseau : **DeepFilterNet 3** (Hendrik Schröter et al.), réécrit ici pour le temps réel. Aucun son ne sort du PC.

| Fichier | Rôle |
|---|---|
| `src/dfn3.rs` | le réseau, trame par trame |
| `src/engine.rs` | découpage, mise à niveau de l'entrée du réseau, modes, recomposition |
| `src/nn.rs`, `src/simd.rs`, `src/fft.rs` | calculs |
| `tools/convert_dfn3.py` | poids officiels → `strong.bin` (GRU en 8 bits, reste en 16 bits) |
| `tools/run.mjs` | passe des WAV dans le module livré, pour mesurer |
| `build.py` | reconstruit tout ; `--verifier` compare à `SHA256SUMS` |

Reconstruire : `python outils/doux.py python app/denoise/build.py DeepFilterNet3_onnx.tar.gz`
(rustc 1.100.1, cible `wasm32-unknown-unknown` ; numpy et onnx 1.19.1 pour les poids).

## Origine des poids
- Archive : `models/DeepFilterNet3_onnx.tar.gz` de https://github.com/Rikorose/DeepFilterNet
  (commit 84d57ec2c08fe08e68a13fb32a58cd7092060a0f), 7 983 136 octets. Son empreinte est vérifiée par `convert_dfn3.py`.
- Licence : code **et** poids sous MIT ou Apache-2.0, au choix (« All code and model weights in this repository are
  dual-licensed »). Nous prenons la MIT, compatible avec l'AGPL-3.0. Mention à garder avec l'appli :

> The MIT License (MIT)
> Copyright (c) 2021 Hendrik Schröter
>
> Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
> documentation files (the "Software"), to deal in the Software without restriction, including without limitation the
> rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit
> persons to whom the Software is furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all copies or substantial portions of the
> Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
> WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
> COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
> OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
