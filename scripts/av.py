"""Synthetic media and file requests for the isolated desktop tests."""
from io import BytesIO
from array import array
import math
import wave
def recording(seconds=24):
    sound=BytesIO()
    with wave.open(sound,'wb') as wav:
        wav.setparams((1,2,16000,0,'NONE',''))
        wavelet=array('h',[int(1900*math.sin(2*math.pi*523*i/16000)) for i in range(16000)])
        wav.writeframes(wavelet.tobytes()*seconds)
    return sound.getvalue()
from gui import channel, writer, url, post, xdo
from PIL import ImageGrab
import os


def share(name,mime,contents,text):
    response=writer.post(url+'files',data={'channel_id':channel},
                         files={'files':(name,contents,mime)},timeout=15)
    response.raise_for_status()
    file=response.json()['file_infos'][0]['id']
    return post(writer,'posts',dict(channel_id=channel,file_ids=[file],message=text))


def region(window,x,y,width,height):
    pos=xdo('getwindowgeometry','--shell',window)
    rect=dict(line.split('=',1) for line in pos.splitlines() if '=' in line)
    left,top=int(rect['X'])+x,int(rect['Y'])+y
    return ImageGrab.grab(xdisplay=os.environ['DISPLAY']).crop((left,top,left+width,top+height))
