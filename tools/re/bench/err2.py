# err.py <prefix>...: mean abs RGB difference to gref15 at the four spots (central W=1153 crop)
import sys, os
REF=os.environ.get('REF','gref15')
from PIL import Image, ImageChops, ImageStat
W=1153; gx=(1920-W)//2
for pre in sys.argv[1:]:
  row=[]
  for n in ['rune_dire','mid','dire_base','river_bot']:
    g=Image.open(f'{REF}/spot-{n}.png').convert('RGB').crop((gx,0,gx+W,1080)).resize((288,270),Image.BOX)
    w=Image.open(f'{pre}{n}_on.window.png').convert('RGB').crop((146,104,1058,958)).resize((288,270),Image.BOX)
    d=ImageStat.Stat(ImageChops.difference(g,w)).mean; mg=ImageStat.Stat(g).mean; mw=ImageStat.Stat(w).mean
    row.append(f'{n} {sum(d)/3:.2f} (mean game {sum(mg)/3:.0f} ours {sum(mw)/3:.0f})')
  print(pre,' | '.join(row))
