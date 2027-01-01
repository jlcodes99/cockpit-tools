import applicationIcon from '../../../src-tauri/icons/256x256.png';

/** Use the same artwork as the packaged desktop app, including its optical padding. */
export function WorkspaceMark({ size = 34 }: { size?: number }) {
  return <img className="workspace-mark" src={applicationIcon} width={size} height={size}
    alt="" aria-hidden="true" draggable={false} />;
}
