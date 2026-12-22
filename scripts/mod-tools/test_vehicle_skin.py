import copy,pathlib,struct,sys,unittest
import numpy as np
sys.path.insert(0,str(pathlib.Path(__file__).parent))
from model_skin import skins,influences,encode_influences,source_indices,patch_skeleton

def bone(name,index,parent,x=0):
 m=np.eye(4);m[0,3]=x
 return dict(name=name,index=index,parent=parent,bind_matrix=m.T.ravel().tolist())

class Scene:
 def __init__(self):
  self.doc={'scenes':[{'nodes':[0]}],'nodes':[{'name':'chassis','children':[1]},{'name':'taillight_l','translation':[1,0,0]}],
            'skins':[{'joints':[0,1],'inverseBindMatrices':0}]}
  m=np.eye(4);m[0,3]=-1;self.binds=np.array([np.eye(4).T.ravel(),m.T.ravel()])
 def entry(self,key,i):return self.doc[key][i]
 def rows(self,*args):return self.binds

class VehicleSkinTests(unittest.TestCase):
 def setUp(self):self.native=[bone('chassis',0,None),bone('taillight_l',1,0,1)];self.scene=Scene()
 def test_joint_order_maps_by_original_name(self):
  self.scene.doc['skins'][0]['joints']=[1,0];self.scene.binds=self.scene.binds[::-1]
  maps,poses=skins(self.scene,self.native);self.assertEqual(maps[0].tolist(),[1,0]);self.assertAlmostEqual(poses[1][0,3],1)
 def test_translated_light_origin_and_inverse_bind(self):
  self.scene.doc['nodes'][1]['translation']=[1.2,0,0];self.scene.binds[1,12]=-1.2
  self.assertAlmostEqual(skins(self.scene,self.native)[1][1][0,3],1.2)
 def test_missing_original_joint_is_rejected(self):
  self.scene.doc['skins'][0]['joints']=[0]
  with self.assertRaisesRegex(ValueError,'every original'):skins(self.scene,self.native)
 def test_changed_hierarchy_is_rejected(self):
  self.scene.doc['scenes'][0]['nodes']=[0,1];self.scene.doc['nodes'][0].pop('children')
  with self.assertRaisesRegex(ValueError,'hierarchy'):skins(self.scene,self.native)
 def test_mismatched_inverse_bind_is_rejected(self):
  self.scene.binds[1,12]=-2
  with self.assertRaisesRegex(ValueError,'inverse bind'):skins(self.scene,self.native)
 def test_rotated_native_joint_is_rejected(self):
  self.scene.doc['nodes'][1]['rotation']=[0,0,1,0];w=np.diag([-1.,-1.,1.,1.]);w[0,3]=1;self.scene.binds[1]=np.linalg.inv(w).T.ravel()
  with self.assertRaisesRegex(ValueError,'orientations'):skins(self.scene,self.native)
 def test_skin_influences_reject_invalid_bone_and_sum(self):
  a={'JOINTS_0':np.array([[0,1,0,0]]),'WEIGHTS_0':np.array([[.5,.5,0,0]])}
  result=influences(a,np.array([7,9]));self.assertEqual(result['_OPENVI_JOINTS'].tolist(),[[7,9,7,7]])
  for values in [np.array([[1.,1,0,0]]),np.array([[-.5,1.5,0,0]])]:
   with self.assertRaises(ValueError):influences({**a,'WEIGHTS_0':values},np.array([7,9]))
  with self.assertRaises(ValueError):influences({**a,'JOINTS_0':np.array([[2,1,0,0]])},np.array([7,9]))
 def test_rigid_and_blended_stream_encodings(self):
  h=[0]*23;h[8]=0x00;a={'_OPENVI_JOINTS':np.array([[347,0,0,0]]),'_OPENVI_WEIGHTS':np.array([[1.,0,0,0]])}
  self.assertEqual(encode_influences(a,h,[(8,20,2,0)])[8],struct.pack('<H',347))
  a['_OPENVI_WEIGHTS']=np.array([[.5,.5,0,0]])
  with self.assertRaises(ValueError):encode_influences(a,h,[(8,20,2,0)])
  h[8]=0x4a;h[6]=0x26;p=encode_influences(a,h,[(8,20,8,0)]);self.assertEqual(sum(p[6]),255);self.assertEqual(len(p[8]),8)
 def test_opaque_provenance_requires_real_integer_vertex(self):
  self.assertEqual(source_indices({'_OPENVI_SOURCE_INDEX':np.array([[2.],[0.]])},3).tolist(),[2,0])
  for x in [-1,3,.5]:
   with self.assertRaises(ValueError):source_indices({'_OPENVI_SOURCE_INDEX':np.array([[x]])},3)
 def test_skeleton_translation_patches_all_three_native_tables_only(self):
  data=bytearray(b'\x55'*2048);info={'skeleton':self.native,'skeleton_layout':{'bones':0,'local_matrices':512,'inverse_matrices':1024}}
  poses={0:np.eye(4),1:np.eye(4)};poses[1][0,3]=2
  before=bytes(data);changes=patch_skeleton(data,info,poses);self.assertEqual(len(changes),1)
  for at,value in [(96,2),(624,2),(1136,-2)]:self.assertAlmostEqual(struct.unpack_from('<f',data,at)[0],value)
  allowed={i for start in [96,624,1136] for i in range(start,start+12)}
  self.assertTrue(all(a==b for i,(a,b) in enumerate(zip(before,data)) if i not in allowed))

if __name__=='__main__':unittest.main()
