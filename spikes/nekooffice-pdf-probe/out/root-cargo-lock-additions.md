# Root Cargo.lock additions for the craft-pdf raster closure

Read-only comparison: `Cargo.lock` (root workspace, 470 packages) vs `spikes/nekooffice-pdf-probe/Cargo.lock` (89 packages).
The probe package `nekooffice-pdf-probe` itself is excluded. `--locked` builds leave both lock files unchanged.

- Already present at the same name+version in root: **47** packages (reused, no new entry).
- New registry packages: **31**.
- New local path packages: **10** (from `vendor/local/` in this probe).
- Total new entries if this closure were added to root: **41**.

## Registry packages

| package | version | checksum (sha256) |
|---|---|---|
| `alloc-no-stdlib` | `2.0.4` | `cc7bb162ec39d46ab1ca8c77bf72e890535becd1751bb45f64c597edb4c8c6b3` |
| `alloc-stdlib` | `0.2.4` | `0e76a019e91224d279006ff972f1e984179a6e9feb050adba6ce8274aef23195` |
| `brotli` | `8.0.4` | `5cc91aac060a7a1e25823bdccbfb6af1875b88f17c6daac97894eed8207166b3` |
| `brotli-decompressor` | `5.0.3` | `3a32acac15fe1967bc3986b2a6347dffc965602354ea6f450ad07e8bfd253583` |
| `color` | `0.3.3` | `2ec7c5eb7a16992b1904d76c517d170ab353b0e0b3d5a0c81a8a0cd1037893cf` |
| `fastrand` | `2.5.0` | `da7c62ceae207dd37ea5b845da6a0696c799f85e97da1ab5b7910be3c1c80223` |
| `font-types` | `0.11.3` | `5b38ad915f6dadd993ced50848a8291a543bd41ca62bc10740d5e64e2ab4cfd7` |
| `glifo` | `0.1.1` | `d99fc21d493812643aae86d53b7bbd02f376434a90317e8a790bc209fdd6605e` |
| `guillotiere` | `0.7.0` | `6b17e70c989c36bad147b27a58d148c0741c51448aa5653436547323e524d0ab` |
| `hayro-ccitt` | `0.3.0` | `9f4d0e94ddd48749f06bbe4e5389fb9799a0c45bcaf00495042076ef05e3241a` |
| `linebender_resource_handle` | `0.1.1` | `d4a5ff6bcca6c4867b1c4fd4ef63e4db7436ef363e0ad7531d1558856bae64f4` |
| `peniko` | `0.6.1` | `839c8299360d2e998bdb106dc0a6cd71dcc5f4df51df1b620361bf50e283cca6` |
| `phf` | `0.13.1` | `c1562dc717473dbaa4c1f85a36410e03c047b2e7df7f45ee938fbef64ae7fadf` |
| `phf_generator` | `0.13.1` | `135ace3a761e564ec88c03a77317a7c6b80bb7f7135ef2544dbe054243b89737` |
| `phf_macros` | `0.13.1` | `812f032b54b1e759ccd5f8b6677695d5268c588701effba24601f6932f8269ef` |
| `phf_shared` | `0.13.1` | `e57fef6bc5981e38c2ce2d63bfa546861309f875b8a75f092d1d54ae2d64f266` |
| `pic-scale` | `0.7.18` | `08309d4344bcf569476558c93dd1f8dce76f40e597f0d0e38b436f5c698b7d70` |
| `proc-macro2` | `1.0.109` | `34611df00ec4384840ce3db3961b9140195898b223594a99760834a95c39a2b0` |
| `pxfm` | `0.2.4` | `26c301690eb006f320690710c034b16ae9951e083276b5c0adc6dce26be3d1ae` |
| `read-fonts` | `0.39.2` | `c4ed38b89c2c77ff968c524145ad65fb010f38af5c7a224b53b81d47ac2daa81` |
| `read-fonts` | `0.44.0` | `d5a0cf4bb6cbce4c29756270d189a5e400ac05e91192161d83a0bcb6e68492e8` |
| `siphasher` | `1.0.6` | `cec46f711611ccc34f2e73b2c8a1ae785dc993c84467a374c7f9f70cc30acfb5` |
| `skrifa` | `0.42.1` | `0c34617370ae968efb7161bb2beb517d9084659aae19e24b89e3db25b46e4564` |
| `skrifa` | `0.47.0` | `526e654b303ff4ad73a5a40b25de2b3ce3d039c5e3b6da5f89ae6e57004cb40f` |
| `stringprep` | `0.1.5` | `7b4df3d392d81bd458a8a621b8bffbd2302a12ffe288a9d931670948749463b1` |
| `thiserror` | `2.0.24` | `c21300cb2a837045128c2d4c73955e9e85128ad08d789c1b41c24ee1b116d8d6` |
| `thiserror-impl` | `2.0.24` | `a34eeede7ab47a68da2c8682932c532f95f05d48040854615b1abea0beb3f2a1` |
| `unicode-normalization` | `0.1.26` | `75cd3fb03d5288b3ba9a1ee103ac7e9cbb59f0b03d64f8ddfcc04dd42758a85d` |
| `vello_common` | `0.0.9` | `19d672facaa2d697285a786cd9d44d614cd2ce54cdc022504bf339f8fff3b750` |
| `zune-core` | `0.5.6` | `7a0c9618cb48dd637f299644aee840956c4e0a4c758e53740bed4f0a780c595a` |
| `zune-jpeg` | `0.5.19` | `e39092388c778273591853da532df6a144145767ed5e4f7ab7c909e1bd59ca15` |

## Local path packages

| package | version | probe path | license metadata |
|---|---|---|---|
| `craft-pdf` | `0.1.0` | `vendor/local/craft-pdf` | MIT OR Apache-2.0 |
| `hayro` | `0.7.1` | `vendor/local/hayro` | Apache-2.0 OR MIT |
| `hayro-cmap` | `0.1.0` | `vendor/local/hayro-cmap` | Apache-2.0 OR MIT |
| `hayro-interpret` | `0.7.0` | `vendor/local/hayro-interpret` | Apache-2.0 OR MIT |
| `hayro-jbig2` | `0.3.0` | `vendor/local/hayro-jbig2` | Apache-2.0 OR MIT |
| `hayro-postscript` | `0.1.0` | `vendor/local/hayro-postscript` | Apache-2.0 OR MIT |
| `hayro-syntax` | `0.7.2` | `vendor/local/hayro-syntax` | Apache-2.0 OR MIT |
| `kurbo` | `0.13.1` | `vendor/local/kurbo` | Apache-2.0 OR MIT |
| `vello_common` | `0.0.8` | `vendor/local/vello_common` | Apache-2.0 OR MIT |
| `vello_cpu` | `0.0.8` | `vendor/local/vello_cpu` | Apache-2.0 OR MIT |

## Same-name packages already in root at another version

These additions create parallel versions in the root lock (or, for `kurbo`, a patched path version alongside the existing registry one). No resolution was attempted and the root lock was not modified.

| package | root version(s) | added version | source |
|---|---|---|---|
| `alloc-no-stdlib` | `3.0.0` | `2.0.4` | registry |
| `alloc-stdlib` | `0.3.0` | `0.2.4` | registry |
| `brotli-decompressor` | `6.4.2` | `5.0.3` | registry |
| `font-types` | `0.12.7` | `0.11.3` | registry |
| `kurbo` | `0.13.2` | `0.13.1` | path |
| `phf` | `0.11.3` | `0.13.1` | registry |
| `phf_generator` | `0.11.3` | `0.13.1` | registry |
| `phf_shared` | `0.11.3` | `0.13.1` | registry |
| `proc-macro2` | `1.0.107` | `1.0.109` | registry |
| `pxfm` | `0.2.2` | `0.2.4` | registry |
| `read-fonts` | `0.41.0` | `0.39.2` | registry |
| `read-fonts` | `0.41.0` | `0.44.0` | registry |
| `siphasher` | `1.0.5` | `1.0.6` | registry |
| `skrifa` | `0.44.0` | `0.42.1` | registry |
| `skrifa` | `0.44.0` | `0.47.0` | registry |
| `thiserror` | `2.0.21` | `2.0.24` | registry |
| `thiserror-impl` | `2.0.21` | `2.0.24` | registry |
| `zune-core` | `0.5.5` | `0.5.6` | registry |
| `zune-jpeg` | `0.5.17` | `0.5.19` | registry |
