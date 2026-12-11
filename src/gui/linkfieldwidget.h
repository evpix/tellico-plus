/***************************************************************************
    Copyright (C) 2026 Tellico-Plus contributors
 ***************************************************************************/

/***************************************************************************
 *                                                                         *
 *   This program is free software; you can redistribute it and/or         *
 *   modify it under the terms of the GNU General Public License as        *
 *   published by the Free Software Foundation; either version 2 of        *
 *   the License, or (at your option) any later version accepted           *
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

#ifndef TELLICO_LINKFIELDWIDGET_H
#define TELLICO_LINKFIELDWIDGET_H

#include "fieldwidget.h"
#include "../datavectors.h"

class QListWidget;
class QListWidgetItem;
class QPushButton;

namespace Tellico {
  namespace Data {
    class Entry;
  }
  namespace GUI {

/**
 * A field widget for editing links between entries.
 *
 * The value of the field is a list of entry ids separated by a semi-colon,
 * in the order in which the links were added. The widget shows a list of
 * linked entries by their titles. Links can be added in any order, removed,
 * and manually reordered with Move Up/Move Down buttons. Double-clicking or
 * pressing Return on a link opens that entry in the entry editor.
 *
 * @author Tellico-Plus contributors
 */
class LinkFieldWidget : public FieldWidget {
Q_OBJECT

public:
  LinkFieldWidget(Data::FieldPtr field, QWidget* parent);
  virtual ~LinkFieldWidget() {}

  virtual QString text() const override;
  virtual void setTextImpl(const QString& text) override;
  /**
   * Sets the entry currently being edited. It is excluded from the
   * list of possible link targets to avoid an entry linking to itself.
   */
  void setCurrentEntry(Data::EntryPtr entry) { m_currentEntry = entry; }

public Q_SLOTS:
  virtual void clearImpl() override;

protected:
  virtual QWidget* widget() override;

private Q_SLOTS:
  void slotAddLink();
  void slotRemoveLink();
  void slotMoveUp();
  void slotMoveDown();
  void slotOpenLink(QListWidgetItem* item);
  void slotUpdateButtons();

private:
  void populateList(const QStringList& ids);

  Data::EntryPtr m_currentEntry;
  QWidget* m_widget;
  QListWidget* m_list;
  QPushButton* m_addButton;
  QPushButton* m_removeButton;
  QPushButton* m_upButton;
  QPushButton* m_downButton;
};

  } // end GUI namespace
} // end namespace
#endif
