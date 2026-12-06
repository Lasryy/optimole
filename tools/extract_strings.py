# Liste tous les textes anglais passés à tr(), trf() et pl() : base des fichiers locales/*.tsv.
# Usage : python tools/extract_strings.py [code_langue]  → affiche aussi ce qui manque dans locales/<code>.tsv
import glob
import re
import sys

STR = r'"((?:[^"\\]|\\.)*)"'
pat = re.compile(r'(?:tr|trf)\(\s*' + STR + r',\s*' + STR, re.S)
plp = re.compile(r'pl\([^,]+,\s*' + STR + r',\s*' + STR + r',\s*' + STR + r',\s*' + STR + r'\)', re.S)

ens = []
for f in sorted(glob.glob('src/**/*.rs', recursive=True)):
    s = open(f, encoding='utf-8').read()
    for _fr, en in pat.findall(s):
        if en not in ens:
            ens.append(en)
    for _a, _b, c, d in plp.findall(s):
        for e in (c, d):
            if e not in ens:
                ens.append(e)

open('tools/english_strings.txt', 'w', encoding='utf-8').write('\n'.join(ens) + '\n')
print(len(ens), 'textes')
if len(sys.argv) > 1:
    done = set()
    for line in open('locales/%s.tsv' % sys.argv[1], encoding='utf-8'):
        if '\t' in line and not line.startswith('#'):
            done.add(line.split('\t', 1)[0])
    miss = [e for e in ens if e not in done]
    print(len(miss), 'manquants')
    for m in miss:
        print(m)
