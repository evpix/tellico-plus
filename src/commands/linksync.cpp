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

#include "linksync.h"
#include "../collection.h"
#include "../entry.h"
#include "../field.h"
#include "../fieldformat.h"
#include "../controller.h"
#include "../tellico_debug.h"

#include <KLocalizedString>

#include <QSet>

using Tellico::Command::LinkSync;
using namespace Tellico;
using Tellico::Data::CollPtr;
using Tellico::Data::EntryPtr;
using Tellico::Data::EntryList;
using Tellico::Data::FieldPtr;

LinkSync::LinkSync(CollPtr coll_, const EntryList& oldEntries_, const EntryList& newEntries_,
                   const QStringList& modifiedFields_, QUndoCommand* parent_)
    : QUndoCommand(parent_)
    , m_coll(coll_)
    , m_oldEntries(oldEntries_)
    , m_newEntries(newEntries_)
    , m_modifiedFields(modifiedFields_)
{
  setText(i18n("Synchronize Entry Links"));
}

LinkSync::~LinkSync() = default;

void LinkSync::redo() {
  if(!m_coll || m_newEntries.isEmpty()) {
    return;
  }
  apply();
  QUndoCommand::redo();
}

void LinkSync::undo() {
  if(!m_coll) {
    return;
  }
  // restore every touched link field to the value saved before the change
  for(const auto& key : m_savedValues.keys()) {
    const QStringList keyParts = key.split(QLatin1Char(':'));
    if(keyParts.count() != 2) {
      continue;
    }
    bool ok;
    const Tellico::Data::ID id = keyParts[0].toInt(&ok);
    EntryPtr entry = ok ? m_coll->entryById(id) : EntryPtr();
    if(entry) {
      entry->setField(keyParts[1], m_savedValues.value(key),
                      false /* no modified date update */);
    }
  }

  EntryList touched;
  for(const auto& key : m_savedValues.keys()) {
    bool ok;
    const Tellico::Data::ID id = key.section(QLatin1Char(':'), 0, 0).toInt(&ok);
    EntryPtr entry = ok ? m_coll->entryById(id) : EntryPtr();
    if(entry && !touched.contains(entry)) {
      touched.append(entry);
    }
  }
  if(!touched.isEmpty()) {
    Controller::self()->modifiedEntries(touched);
  }
  QUndoCommand::undo();
}

void LinkSync::apply() {
  // find the link fields among the modified ones
  QList<FieldPtr> linkFields;
  foreach(FieldPtr field, m_coll->fields()) {
    if(field->type() == Data::Field::Link &&
       (m_modifiedFields.isEmpty() || m_modifiedFields.contains(field->name()))) {
      linkFields.append(field);
    }
  }
  if(linkFields.isEmpty()) {
    return;
  }

  const QString keyTemplate = QStringLiteral("%1:%2");
  EntryList touched;

  // For every edited entry compute the link delta and update the link lists
  // of the entries it points to. This keeps the relation symmetric:
  // removing a link on one entry removes the back-reference on the other,
  // adding one appends the back-reference at the end of the other list,
  // preserving the order in which the links were added.
  for(int i = 0; i < m_newEntries.count() && i < m_oldEntries.count(); ++i) {
    EntryPtr newEntry = m_newEntries[i];
    EntryPtr oldEntry = m_oldEntries[i];
    if(!newEntry || newEntry->id() < 0) {
      continue;
    }
    const Tellico::Data::ID editedId = newEntry->id();

    foreach(FieldPtr field, linkFields) {
      const QString fieldName = field->name();

      const QList<Tellico::Data::ID> oldIds = oldEntry ? oldEntry->linkIds(fieldName)
                                                       : QList<Tellico::Data::ID>();
      const QList<Tellico::Data::ID> newIds = newEntry->linkIds(fieldName);

      // ids removed by this edit and ids added by this edit
      QList<Tellico::Data::ID> removedIds;
      foreach(Tellico::Data::ID id, oldIds) {
        if(!newIds.contains(id)) {
          removedIds.append(id);
        }
      }
      QList<Tellico::Data::ID> addedIds;
      foreach(Tellico::Data::ID id, newIds) {
        if(!oldIds.contains(id)) {
          addedIds.append(id);
        }
      }

      foreach(Tellico::Data::ID id, removedIds) {
        EntryPtr target = m_coll->entryById(id);
        if(!target || target == newEntry) {
          continue;
        }
        const QString key = keyTemplate.arg(target->id()).arg(fieldName);
        if(!m_savedValues.contains(key)) {
          m_savedValues.insert(key, target->field(fieldName));
        }
        QStringList values;
        foreach(const QString& value, FieldFormat::splitValue(target->field(fieldName))) {
          if(value.toInt() != editedId) {
            values << value;
          }
        }
        target->setField(fieldName, values.join(FieldFormat::delimiterString()),
                         false /* no modified date update */);
        if(!touched.contains(target)) {
          touched.append(target);
        }
      }

      foreach(Tellico::Data::ID id, addedIds) {
        EntryPtr target = m_coll->entryById(id);
        if(!target || target == newEntry) {
          continue;
        }
        const QString key = keyTemplate.arg(target->id()).arg(fieldName);
        if(!m_savedValues.contains(key)) {
          m_savedValues.insert(key, target->field(fieldName));
        }
        QStringList values = FieldFormat::splitValue(target->field(fieldName));
        const QString editedIdStr = QString::number(editedId);
        if(!values.contains(editedIdStr)) {
          values << editedIdStr;
        }
        target->setField(fieldName, values.join(FieldFormat::delimiterString()),
                         false /* no modified date update */);
        if(!touched.contains(target)) {
          touched.append(target);
        }
      }
    }
  }

  if(!touched.isEmpty()) {
    Controller::self()->modifiedEntries(touched);
  }
}



/***************************************************************************
 * LinkCleanup
 */

LinkCleanup::LinkCleanup(CollPtr coll_, const EntryList& removedEntries_, QUndoCommand* parent_)
    : QUndoCommand(parent_)
    , m_coll(coll_)
    , m_removedEntries(removedEntries_)
{
  setText(i18n("Clean Up Entry Links"));
}

LinkCleanup::~LinkCleanup() = default;

void LinkCleanup::redo() {
  if(!m_coll || m_removedEntries.isEmpty()) {
    return;
  }

  // every entry that is being removed
  QList<Tellico::Data::ID> removedIds;
  foreach(EntryPtr entry, m_removedEntries) {
    if(entry->id() > -1) {
      removedIds.append(entry->id());
    }
  }

  // remove those ids from every remaining entry's link fields
  foreach(EntryPtr other, m_coll->entries()) {
    if(m_removedEntries.contains(other)) {
      continue;
    }
    foreach(FieldPtr field, m_coll->fields()) {
      if(field->type() != Data::Field::Link) {
        continue;
      }
      const QString fieldName = field->name();
      const QString oldValue = other->field(fieldName);
      if(oldValue.isEmpty()) {
        continue;
      }
      bool changed = false;
      QStringList values;
      foreach(const QString& value, FieldFormat::splitValue(oldValue)) {
        if(removedIds.contains(value.toInt())) {
          changed = true;
        } else {
          values << value;
        }
      }
      if(changed) {
        const QString key = QStringLiteral("%1:%2").arg(other->id()).arg(fieldName);
        if(!m_savedValues.contains(key)) {
          m_savedValues.insert(key, oldValue);
        }
        other->setField(fieldName, values.join(FieldFormat::delimiterString()),
                        false /* no modified date update */);
      }
    }
  }
}

void LinkCleanup::undo() {
  if(!m_coll || m_savedValues.isEmpty()) {
    return;
  }
  for(const auto& key : m_savedValues.keys()) {
    const QStringList keyParts = key.split(QLatin1Char(':'));
    if(keyParts.count() != 2) {
      continue;
    }
    bool ok;
    const Tellico::Data::ID id = keyParts[0].toInt(&ok);
    EntryPtr entry = ok ? m_coll->entryById(id) : EntryPtr();
    if(entry) {
      entry->setField(keyParts[1], m_savedValues.value(key),
                      false /* no modified date update */);
    }
  }
}
