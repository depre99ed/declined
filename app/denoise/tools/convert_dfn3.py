"""Convertit les poids officiels de DeepFilterNet 3 (ONNX) au format du moteur Rust.

    python convert_dfn3.py DeepFilterNet3_onnx.tar.gz strong.bin

GRU en entiers 8 bits (une échelle par ligne), le reste en flottants 16 bits. L'ordre suit src/dfn3.rs.
"""
import hashlib, io, sys, tarfile
import numpy as np, onnx
from onnx import numpy_helper

SHA = "c94d91f70911001c946e0fabb4aa9adc37045f45a03b56008cb0c8244cb63616"


def main(src, dst):
    raw = open(src, "rb").read()
    got = hashlib.sha256(raw).hexdigest()
    if got != SHA:
        sys.exit(f"Archive inattendue : {got}")
    tar = tarfile.open(fileobj=io.BytesIO(raw))
    out = []
    half = lambda a: out.append(np.ascontiguousarray(a, "<f2").tobytes())
    full = lambda a: out.append(np.ascontiguousarray(a, "<f4").tobytes())

    def graph(name):
        g = onnx.load_from_string(tar.extractfile(f"tmp/export/{name}.onnx").read()).graph
        v = {i.name: numpy_helper.to_array(i) for i in g.initializer}
        for n in g.node:
            if n.op_type == "Constant":
                v[n.output[0]] = numpy_helper.to_array(n.attribute[0].t)
        nodes = [n for n in g.node if n.op_type in ("Conv", "ConvTranspose", "Einsum", "GRU")]
        return v, nodes

    def quant(a):  # [lignes, colonnes]
        s = np.abs(a).max(1) / 127
        s[s == 0] = 1
        full(s)
        out.append(np.clip(np.rint(a / s[:, None]), -127, 127).astype(np.int8).tobytes())

    def gru(v, n):
        w, r, b = (v[n.input[i]][0] for i in (1, 2, 3))
        quant(w)
        quant(r)
        full(b[:768])
        full(b[768:])

    dw = lambda w: half(w.reshape(64, 3).T)
    def pw(v, n):
        w = v[n.input[1]]
        half(w.reshape(w.shape[0], -1).T)
        half(v[n.input[2]])

    v, N = graph("enc")
    conv = [n for n in N if n.op_type == "Conv"]
    ein = [n for n in N if n.op_type == "Einsum"]
    w = v[conv[0].input[1]]  # [64,1,3 instants,3 raies]
    half(w.reshape(64, 9).T)
    half(v[conv[0].input[2]])
    for i in (1, 3, 5):
        dw(v[conv[i].input[1]])
        pw(v, conv[i + 1])
    w = v[conv[7].input[1]].reshape(64, 9)
    half(w[:32].T)
    half(w[32:].T)
    pw(v, conv[8])
    dw(v[conv[9].input[1]])
    pw(v, conv[10])
    half(v[ein[0].input[1]])
    half(v[ein[1].input[1]])
    gru(v, [n for n in N if n.op_type == "GRU"][0])
    half(v[ein[2].input[1]])
    half([a for k, a in v.items() if a.shape == (512, 1)][0])
    half(v["lsnr_fc.0.bias"])

    v, N = graph("erb_dec")
    conv = [n for n in N if n.op_type.startswith("Conv")]
    ein = [n for n in N if n.op_type == "Einsum"]
    half(v[ein[0].input[1]])
    for n in N:
        if n.op_type == "GRU":
            gru(v, n)
    half(v[ein[1].input[1]])
    # ordre du graphe : conv3p, convt3 (dw, pw), conv2p, convt2, conv1p, convt1, conv0p, sortie
    for i in (0, 3, 6, 9):
        half(v[conv[i].input[1]].reshape(64))
        half(v[conv[i].input[2]])
    for i in (1, 4, 7):
        dw(v[conv[i].input[1]])
        pw(v, conv[i + 1])
    dw(v[conv[10].input[1]])
    half(v[conv[10].input[2]])

    v, N = graph("df_dec")
    conv = [n for n in N if n.op_type == "Conv"]
    ein = {n.input[1]: v[n.input[1]] for n in N if n.op_type == "Einsum"}
    half(ein["df_gru.linear_in.0.weight"])
    for n in N:
        if n.op_type == "GRU":
            gru(v, n)
    half(ein["df_skip.weight"])
    half(ein["df_out.0.weight"])
    w = v[conv[0].input[1]].reshape(10, 32, 5)
    for g in range(2):  # [32][instant × 5 sorties, complété à 28]
        a = w[g * 5 : g * 5 + 5].transpose(1, 2, 0).reshape(32, 25)
        half(np.pad(a, ((0, 0), (0, 3))))
    pw(v, conv[1])
    data = b"".join(out)
    open(dst, "wb").write(data)
    print(f"{dst} : {len(data)} octets, sha256 {hashlib.sha256(data).hexdigest()}")


main(*sys.argv[1:3])
