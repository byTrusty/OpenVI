"""Template-bound vehicle skinning. Existing bone identities and orientations only.

Native bone/declaration layouts follow the pinned SixNG reader (GPL-3.0).
Opaque channels are copied only through explicit, checked source-vertex indices.
"""
import struct
import numpy as np

ROT = np.array([[1., 0, 0, 0], [0, 0, -1., 0], [0, 1., 0, 0], [0, 0, 0, 1.]])


def skins(scene, native):
    from model_source import node_matrix, integer
    doc = scene.doc
    by_name = {b['name']: b for b in native}
    if len(by_name) != len(native) or not native:
        raise ValueError('Original vehicle skeleton has ambiguous names')
    worlds, parents, active = {}, {}, set()
    def walk(i, parent, parent_world):
        integer(i, 'node index')
        if i in active or i in worlds:
            raise ValueError('Vehicle joint graph is cyclic or multiply instanced')
        active.add(i);node = scene.entry('nodes', i)
        parents[i] = parent;worlds[i] = parent_world @ node_matrix(node)
        for child in node.get('children', []):walk(child, i, worlds[i])
        active.remove(i)
    for root in scene.entry('scenes', doc.get('scene', 0)).get('nodes', []):walk(root, None, np.eye(4))
    maps, desired = [], {}
    for skin in doc.get('skins', []):
        joints = skin.get('joints', [])
        if len(joints) != len(native) or len(set(joints)) != len(joints):
            raise ValueError('Retain every original vehicle joint exactly once per skin')
        names = [scene.entry('nodes', i).get('name') for i in joints]
        if len(set(names)) != len(names) or set(names) != set(by_name):
            raise ValueError('Vehicle skin must retain the original joint names')
        lookup = dict(zip(joints, names, strict=True))
        if 'inverseBindMatrices' not in skin:
            raise ValueError('Vehicle skin requires inverse bind matrices')
        binds = scene.rows(skin['inverseBindMatrices'], 'MAT4')
        if len(binds) != len(joints):raise ValueError('Vehicle inverse bind count differs from joints')
        mapping = []
        for j, node_id in enumerate(joints):
            if node_id not in worlds:raise ValueError('Vehicle joint is outside the selected scene')
            name = names[j];original = by_name[name];parent = parents[node_id]
            while parent is not None and parent not in lookup:parent = parents[parent]
            expected_parent = None if original['parent'] is None else native[original['parent']]['name']
            if (lookup.get(parent) if parent is not None else None) != expected_parent:
                raise ValueError(f'{name}: original bone hierarchy changed')
            world = worlds[node_id]
            if not np.allclose(world @ binds[j].reshape(4, 4).T, np.eye(4), atol=0.0003):
                raise ValueError(f'{name}: joint and inverse bind matrix disagree at rest')
            target = ROT @ world @ ROT.T
            old = np.asarray(original['bind_matrix']).reshape(4, 4).T
            if not np.allclose(target[:3, :3], old[:3, :3], atol=0.0003):
                raise ValueError(f'{name}: vehicle import currently preserves original joint orientations')
            # Preserve exact native orientation; accept only finite translated origins.
            target[:3, :3] = old[:3, :3]
            index = original['index']
            if index in desired and not np.allclose(desired[index], target, atol=0.0002):
                raise ValueError(f'{name}: LOD skins disagree about the joint transform')
            desired[index] = target;mapping.append(index)
        maps.append(np.asarray(mapping, dtype=np.uint16))
    if not maps:raise ValueError('Original rigged vehicle requires a skinned replacement')
    return maps, desired


def influences(attrs, mapping):
    if 'JOINTS_0' not in attrs or 'WEIGHTS_0' not in attrs or any(k in attrs for k in ['JOINTS_1', 'WEIGHTS_1']):
        raise ValueError('Vehicle vertices require one set of up to four joint influences')
    joints, weights = attrs['JOINTS_0'], attrs['WEIGHTS_0']
    if (joints.shape[1] != 4 or weights.shape != joints.shape or
        np.any(joints != np.floor(joints)) or np.any(joints < 0) or np.any(joints >= len(mapping)) or
        np.any(weights < 0) or np.any(weights > 1) or not np.allclose(weights.sum(axis=1), 1, atol=.0001)):
        raise ValueError('Invalid vehicle joint indices or weights')
    return {**attrs, '_OPENVI_JOINTS': mapping[joints.astype(int)], '_OPENVI_WEIGHTS': weights}


def encode_influences(attrs, header, channels):
    joints, weights = attrs.get('_OPENVI_JOINTS'), attrs.get('_OPENVI_WEIGHTS')
    if joints is None:
        if header[8]:raise ValueError('Vehicle geometry lost its skin weights')
        return {}
    width = next((width for slot, _, width, _ in channels if slot == 8), 0)
    fmt = header[8] & 255
    if fmt == 0 and width in (1, 2):
        if np.any(weights[:, 0] < .99999) or np.any(weights[:, 1:] > .00001):
            raise ValueError('Original rigid geometry cannot store blended skin weights')
        if width == 1 and np.any(joints[:,0]>255):raise ValueError('Native rigid joint index exceeds its byte encoding')
        return {8: joints[:, 0].astype('u1' if width==1 else '<u2').tobytes()}
    if ((fmt in (0, 0x25) and width==4) or (fmt in (0, 0x4a) and width==8)):
        if width==4 and np.any(joints>255):raise ValueError('Native blend joint index exceeds its byte encoding')
        result={8:joints.astype('u1' if width==4 else '<u2').tobytes()}
        if not header[6]:
            if np.any(weights[:,0]<.99999) or np.any(weights[:,1:]>.00001):raise ValueError('Original layout has no blend-weight stream')
            return result
        if header[6]&255 != 0x26:raise ValueError('Unsupported native blend-weight encoding')
        rounded = np.rint(weights * 255).astype(int)
        rounded[np.arange(len(rounded)), weights.argmax(axis=1)] += 255 - rounded.sum(axis=1)
        if np.any(rounded < 0) or np.any(rounded > 255):raise ValueError('Invalid quantized vehicle weights')
        result[6]=rounded.astype('u1').tobytes();return result
    raise ValueError('Original vehicle skin encoding is not supported')


def source_indices(attrs, old_count):
    values = attrs.get('_OPENVI_SOURCE_INDEX')
    if values is None:return None
    if values.shape[1] != 1 or np.any(values < 0) or np.any(values >= old_count) or np.any(values != np.floor(values)):
        raise ValueError('Invalid native source-vertex provenance')
    return values[:, 0].astype(int)


def patch_skeleton(system, info, desired):
    if not desired:return []
    layout = info.get('skeleton_layout')
    if not layout:raise ValueError('Original native skeleton layout is unavailable')
    originals = info['skeleton'];old_world = [np.asarray(b['bind_matrix']).reshape(4, 4).T for b in originals]
    changed = []
    for i, target in desired.items():
        if np.allclose(target, old_world[i], atol=0.00002):continue
        bone = originals[i];parent = bone['parent']
        local = np.linalg.inv(desired[parent]) @ target if parent is not None else target
        rec = layout['bones'] + 80*i;matrix = layout['local_matrices'] + 64*i;ibm = layout['inverse_matrices'] + 64*i
        if max(rec+80, matrix+64, ibm+64) > len(system):raise ValueError('Native skeleton table exceeds system section')
        # Alter only translations. Native flags, hashes, rotations, scales, padding,
        # parent tables, and the non-affine matrix words remain byte-for-byte original.
        for at, vector in [(rec+16, local[:3, 3]), (matrix+48, local[:3, 3]), (ibm+48, np.linalg.inv(target)[:3, 3])]:
            struct.pack_into('<3f', system, at, *vector)
        changed.append({'index': i, 'name': bone['name'], 'pivot': target[:3, 3].tolist(),
                        'translation': local[:3, 3].tolist(), 'bind_matrix': target.T.ravel().tolist()})
    return changed
