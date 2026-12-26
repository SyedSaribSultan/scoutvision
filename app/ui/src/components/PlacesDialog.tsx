import type { LibraryPlace } from '../contract'
import { useActions, useDialog, useUi } from '../hooks'
import { placeNote } from '../library'
import { Dialog, Main, Other } from './Dialog'

/** Every folder the library is made of. Movies & TV always stays, because films that arrive go there. */
export function PlacesDialog() {
  const { addFolder, closeDialog } = useActions()
  const isOpen = useDialog()?.kind === 'folders'
  const places = useUi((ui) => ui.library?.places)
  const error = useUi((ui) => ui.dialogError)
  if (!isOpen) return null
  return (
    <Dialog title="Where your films are" submit={addFolder} leave={closeDialog} buttons={<><Main>Add a folder</Main><Other onClick={closeDialog}>Done</Other></>}>
      <ul className="places">
        <li className="place">
          <div className="place-words">
            <p className="place-name">Movies & TV</p>
            <p className="place-note">In your Downloads. New films go here.</p>
          </div>
        </li>
        {places?.map((place) => <Place key={place.path} place={place} />)}
      </ul>
      {error ? <p className="dialog-error" role="alert">{error}</p>
        : <p className="dialog-small">{places?.length ? 'Your files stay where they are when you take a folder off.' : 'Add any other folder with films, also one on another drive.'}</p>}
    </Dialog>
  )
}

function Place({ place }: { place: LibraryPlace }) {
  const { takeOffFolder } = useActions()
  const folder = useUi((ui) => ui.library?.folder?.folders.find(({ path }) => path === place.path))
  const note = placeNote(place, folder)
  return (
    <li className="place" data-away={place.state !== 'here'}>
      <div className="place-words">
        <p className="place-name" data-tip={place.path} data-may-shorten>{place.title}</p>
        <p className="place-note" data-tip={note} data-may-shorten>{note}</p>
      </div>
      <button type="button" className="button" aria-label={`Take ${place.title} off`} onClick={() => takeOffFolder(place.path)}>Take off</button>
    </li>
  )
}
