/***************************************************************************
    Copyright (C) 2026 Tellico-Plus contributors
 ***************************************************************************/

/***************************************************************************
 *                                                                         *
 *   This program is free software; you can redistribute it and/or         *
 *   modify it under the terms of the GNU General Public License as        *
 *   published by the Free Software Foundation; either version 2 of        *
 *   the License or (at your option) any later version accepted           *
 *   by the membership of KDE e.V. (or its successor approved by           *
 *   the membership of KDE e.V.), which shall act as a proxy               *
 *   defined in Section 14 of version 3 of the license.                    *
 *                                                                         *
 *   This program is distributed in the hope that it will be useful,       *
 *   but WITHOUT ANY WARRANTY; without even the implied warranty of        *
 *   MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the         *
 *   GNU General Public License for more details.                          *
 *                                                                         *
 *   You should have received a copy of the GNU General Public License    *
 *   along with this program.  If not, see <http://www.gnu.org/licenses/>. *
 *                                                                         *
 ***************************************************************************/

#ifndef TELLICO_LINKSYNC_H
#define TELLICO_LINKSYNC_H

#include "../datavectors.h"

#include <QUndoCommand>
#include <QHash>
#include <QStringList>

namespace Tellico {
  namespace Data {
    class Entry;
  }

  namespace Command {

/**
 * An undoable command that synchronizes the back-references of entry links.
 *
 * When entry A gets a link to entry B, entry B must also get a link back
 * to entry A so the link list is visible on every linked entry. This
 * command updates the link fields of all entries affected by an edit
 * and restores the previous values on undo.
 *
 * @author Tellico-Plus contributors
 */
class LinkSync : public QUndoCommand {

public:
  /**
   * @param coll The collection owning the entries
   * @param oldEntries The entries before the edit
   * @param newEntries The same entries after the edit
   * @param modifiedFields The names of the modified fields
   * @param parent An optional parent command
   */
  LinkSync(Data::CollPtr coll, const Data::EntryList& oldEntries,
           const Data::EntryList& newEntries, const QStringList& modifiedFields,
           QUndoCommand* parent = nullptr);
  ~LinkSync();

  virtual void redo() override;
  virtual void undo() override;

private:
  void apply();

  Data::CollPtr m_coll;
  Data::EntryList m_oldEntries;
  Data::EntryList m_newEntries;
  QStringList m_modifiedFields;
  // maps "entryid:fieldname" to the old field value, saved before the first change
  QHash<QString, QString> m_savedValues;
};

/**
 * An undoable command that removes links pointing to deleted entries.
 *
 * When an entry is removed from the collection, every link to it in the
 * other entries' link fields becomes dangling. This command removes those
 * ids on redo and puts the original values back on undo.
 *
 * @author Tellico-Plus contributors
 */
class LinkCleanup : public QUndoCommand {

public:
  LinkCleanup(Data::CollPtr coll, const Data::EntryList& removedEntries, QUndoCommand* parent = nullptr);
  ~LinkCleanup();

  virtual void redo() override;
  virtual void undo() override;

private:
  Data::CollPtr m_coll;
  Data::EntryList m_removedEntries;
  // maps "entryid:fieldname" to the old field value
  QHash<QString, QString> m_savedValues;
};

  } // end namespace
}
#endif
